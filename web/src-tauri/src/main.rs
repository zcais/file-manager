// T5 app-tauri：L3 编排层
// commands: search_files(内存索引即输即搜) / list_children(目录浏览) / path_of(FRN→路径) / index_status
// events:   fs://changed —— monitor 线程语义归并变更实时推送
// 门禁适配（2026-12 实测定论）：QUERY 被拦走 fsutil-fallback（monitor 内置），READ 用 GENERIC_READ 句柄

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use monitor::Change;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State};

mod search_syntax;
mod tags;

// ---------- 内存索引（T2 已验证结构：arena 名字区 + 24B 记录 + frn 排序数组） ----------

#[derive(Clone, Serialize)]
struct Entry {
    frn: u64,
    parent: u64,
    vol: u8, // 多卷：卷 ID（frn_key = vol<<56 | frn，跨卷不冲突）
    #[serde(skip_serializing)]
    name_off: u32,
    name_len: u16,
    #[serde(skip_serializing)]
    py_off: u32, // py_full/py_init 字节偏移（与 name_off 独立）
    #[serde(skip_serializing)]
    py_len: u32, // 拼音段字节数（0=未生成）
    is_dir: bool,
}

/// 复合键：卷 ID 占高 8 位（0xC0 vol_id 映射），低 56 位 FRN——两卷同 FRN 不冲突
fn frn_key(vol: u8, frn: u64) -> u64 {
    ((vol as u64) << 56) | (frn & 0x00FF_FFFF_FFFF_FFFF)
}
fn key_vol(key: u64) -> u8 {
    (key >> 56) as u8
}
fn key_frn(key: u64) -> u64 {
    key & 0x00FF_FFFF_FFFF_FFFF
}

struct MemoryIndex {
    names: Vec<u8>,
    starts: Vec<u32>, // starts[i] = 第 i 个名字起始偏移（+末尾哨兵）
    entries: Vec<Entry>,
    frn_idx: Vec<(u64, u32)>, // 排序数组 + 二分（键=frn_key）
    // FR-02·拼音检索（M2）：平行 arena；开关关闭时为空
    py_full: Vec<u8>,
    py_init: Vec<u8>,
    py_search: bool,
}

impl Default for MemoryIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryIndex {
    fn new() -> Self {
        Self {
            names: Vec::with_capacity(1 << 26),
            starts: vec![0],
            entries: Vec::new(),
            frn_idx: Vec::new(),
            py_full: Vec::new(),
            py_init: Vec::new(),
            py_search: false,
        }
    }

    /// 开关（建库前设置；开启后 add() 生成拼音串）
    fn set_pinyin(&mut self, on: bool) {
        self.py_search = on;
    }

    /// 名字的拼音串：(全拼, 首字母)，全小写；非汉字原样保留
    /// pinyin 0.10 静态单读音（多音字误差已知，如 重庆→zhongqing；汉字原文匹配不受影响）
    fn pinyin_of(name: &str) -> (String, String) {
        use pinyin::ToPinyin;
        let mut full = String::with_capacity(name.len() * 3);
        let mut initials = String::with_capacity(name.len());
        for ch in name.chars() {
            match ch.to_pinyin() {
                Some(py) => {
                    full.push_str(py.plain());
                    initials.push_str(py.first_letter());
                }
                None => {
                    full.push(ch);
                    initials.push(ch);
                }
            }
        }
        (full.to_lowercase(), initials.to_lowercase())
    }

    fn add(&mut self, vol: u8, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
        let off = self.names.len() as u32;
        let mut name_s = String::with_capacity(name.len() * 2);
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\u{FFFD}');
            let enc = s.encode_utf8(&mut buf);
            self.names.extend_from_slice(enc.as_bytes());
            name_s.push_str(enc);
        }
        // starts[i] = 第 i 个名字的起始偏移（ends 与下一项起始重合，末尾哨兵由 finalize 补）
        let start_idx = self.entries.len();
        if self.starts.len() == start_idx + 1 {
            self.starts[start_idx] = off; // 覆盖上一轮的哨兵
        }
        self.starts.push(self.names.len() as u32);
        let idx = self.entries.len() as u32;
        self.entries.push(Entry {
            frn,
            parent,
            vol,
            name_off: start_idx as u32, // name_off = starts 数组下标（不是字节偏移！）
            name_len: (self.names.len() as u32 - off) as u16,
            py_off: 0, // 拼音段写入时赋真值
            py_len: 0,
            is_dir,
        });
        self.frn_idx.push((frn_key(vol, frn), idx));
        // 拼音段：自描述 (py_off, py_len)，无邻接依赖
        if self.py_search {
            let (full, initials) = Self::pinyin_of(&name_s);
            let e = self.entries.last_mut().unwrap();
            e.py_off = self.py_full.len() as u32;
            e.py_len = full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
        }
    }

    fn finalize(&mut self) {
        // 不变式由 add() 维护：starts.len() == entries.len() + 1（末项即名字区总长哨兵）
        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
        if self.py_search {
            debug_assert_eq!(self.py_full.len(), self.py_init.len());
        }
    }

    /// FR-09 删除同步：墓碑标记（frn=u64::MAX 使二分失效即不可检索）。
    /// arena 空间不回收（重构时统一压实）；子树由调用方递归处理
    fn remove(&mut self, vol: u8, frn: u64) {
        let key = frn_key(vol, frn);
        if let Ok(i) = self.frn_idx.binary_search_by_key(&key, |e| e.0) {
            let e_idx = self.frn_idx[i].1 as usize;
            self.entries[e_idx].frn = u64::MAX;
            self.frn_idx.remove(i);
        }
    }

    /// FR-09 重命名同步：重写 arena 内名字（原地，新名 ≤ 旧名 UTF-8 长度时零迁移；
    /// 更长则追加新段改指向，旧空间留待压实）
    fn rename(&mut self, vol: u8, frn: u64, new_name: &[u16]) {
        let key = frn_key(vol, frn);
        let Ok(i) = self.frn_idx.binary_search_by_key(&key, |e| e.0) else {
            return;
        };
        let e_idx = self.frn_idx[i].1 as usize;
        // 统一「追加+指向」：names 与 py 平行 arena 各推一段（锁步），旧空间留待压实
        let mut buf = [0u8; 4];
        let slot = self.starts.len() - 1; // 哨兵槽=本次起始
        let off = self.names.len() as u32;
        let mut name_s = String::with_capacity(new_name.len() * 2);
        for &c in new_name {
            let ch = char::from_u32(c as u32).unwrap_or('\u{FFFD}');
            let enc = ch.encode_utf8(&mut buf);
            self.names.extend_from_slice(enc.as_bytes());
            name_s.push_str(enc);
        }
        self.starts[slot] = off;
        self.starts.push(self.names.len() as u32);
        self.entries[e_idx].name_off = slot as u32;
        self.entries[e_idx].name_len = (self.names.len() as u32 - off) as u16;
        if self.py_search {
            let (full, initials) = Self::pinyin_of(&name_s);
            let e = &mut self.entries[e_idx];
            e.py_off = self.py_full.len() as u32;
            e.py_len = full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
        }
    }

    fn name_of(&self, e: &Entry) -> &str {
        let s = self.starts[e.name_off as usize] as usize;
        let e_ = self.starts[e.name_off as usize + 1] as usize;
        std::str::from_utf8(&self.names[s..e_]).unwrap_or("")
    }

    fn find_by_frn(&self, key: u64) -> Option<&Entry> {
        self.frn_idx
            .binary_search_by_key(&key, |e| e.0)
            .ok()
            .map(|i| &self.entries[self.frn_idx[i].1 as usize])
    }

    /// FRN → 完整路径（父链回溯 + 迭代）。
    /// 终止条件：parent==自身（MFT 根）、parent==0/5（裸根值，walk 路线）、
    /// 或 parent 低位==5 且带序号高位（NTFS 卷根的真实 FRN，如 0x5_000000000005）。
    /// 全程在 frn_key 空间内（同卷父链，卷位不变）
    fn path_of(&self, vol: u8, frn: u64) -> Option<String> {
        let mut parts = Vec::new();
        let mut cur = frn;
        for _ in 0..64 {
            let e = self.find_by_frn(frn_key(vol, cur))?;
            let plow = e.parent & 0x0000_FFFF_FFFF_FFFF;
            let at_root = e.parent == cur || e.parent == 0 || e.parent == 5 || (plow == 5 && e.parent > 5);
            parts.push(self.name_of(e).to_string());
            if at_root {
                break;
            }
            cur = e.parent;
        }
        parts.reverse();
        Some(parts.join("\\"))
    }

    /// 即输即搜：全部小写子串匹配（检索时按需小写），原子配额早停（T2 实测热点 <6ms）
    fn search(&self, query: &str, limit: usize) -> (Vec<Hit>, usize) {
        let q = query.to_lowercase();
        if q.is_empty() {
            return (Vec::new(), 0);
        }
        let py_ok = self.py_search && self.py_full.len() == self.py_init.len();
        let quota = Arc::new(AtomicUsize::new(limit));
        let hits: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
        let total = AtomicUsize::new(0);
        let t0 = Instant::now();
        self.entries.par_iter().for_each(|e| {
            if quota.load(Ordering::Relaxed) == 0 {
                return;
            }
            let s = self.starts[e.name_off as usize] as usize;
            let en = self.starts[e.name_off as usize + 1] as usize;
            let name = std::str::from_utf8(&self.names[s..en]).unwrap_or("");
            let mut matched = if name.is_char_boundary(0) {
                name.to_lowercase().contains(&q)
            } else {
                false
            };
            // 拼音兜底：全拼或首字母命中（自描述段 py_off/py_len，无邻接依赖）
            if !matched && py_ok && e.py_len > 0 {
                let ps = e.py_off as usize;
                let pe = ps + e.py_len as usize;
                if pe <= self.py_full.len() {
                    let full = std::str::from_utf8(&self.py_full[ps..pe]).unwrap_or("");
                    let ini = std::str::from_utf8(&self.py_init[ps..pe]).unwrap_or("");
                    matched = full.contains(&q) || ini.contains(&q);
                }
            }
            if matched {
                total.fetch_add(1, Ordering::Relaxed);
                if quota.fetch_sub(1, Ordering::Relaxed) > 0 {
                    hits.lock().unwrap().push(Hit {
                        // 前端卷标识：卷字母直接内嵌（多卷后由 path 前缀区分）
                        frn: format!("{}:{}", e.vol, e.frn),
                        parent: format!("{}:{}", e.vol, e.parent),
                        name: name.to_string(),
                        is_dir: e.is_dir,
                        path: None,
                        size: 0,
                        mtime: 0,
                    });
                }
            }
        });
        let mut v = hits.into_inner().unwrap();
        v.sort_by(|a, b| (!a.is_dir).cmp(&(!b.is_dir)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        let _ = t0.elapsed();
        (v, total.load(Ordering::Relaxed))
    }
}

struct AppState {
    idx: RwLock<MemoryIndex>,
    store: Mutex<Option<Store>>,
    // 多卷注册表：(vol_id, root 如 "D:", sqlite_volume_id)——vol_id 是 0..255 索引键
    volumes: Mutex<Vec<(u8, String, i64)>>,
    tagdb: tags::TagDb,
    // 兼容期保留：首个卷（=默认建库卷）
    volume: Mutex<String>,
    db_path: Mutex<String>,
    // 版本管理（T6）：快照库独立于索引库——只追加，绝不被 rebuild 冲掉
    versions: Mutex<Option<versioning::Versions>>,
    versions_root: Mutex<String>,
    // 受管目录（自动快照范围），设置页可改；启动时读 FM_MANAGED_DIRS（分号分隔）
    managed_dirs: Mutex<Vec<String>>,
    // FR-16 排除规则：目录前缀（D:\VM）或通配符（*.tmp、$RECYCLE.BIN）；建库+监听双重过滤
    excludes: Mutex<Vec<String>>,
    // 自动快照防抖：frn → 上次入队时刻；500ms 窗口内的重复 Modified 不重复快照
    debounce: Mutex<std::collections::HashMap<u64, std::time::Instant>>,
    // 自动快照任务队列（独立线程消费，不阻塞监听线程）
    snap_tx: Mutex<Option<std::sync::mpsc::Sender<PathBuf>>>,
}

static VERSION_DEBOUNCE_MS: u64 = 500;

fn managed_contains(managed: &[String], volume: &str, path: &Path) -> bool {
    let ps = path.to_string_lossy();
    for m in managed {
        let m_norm = m.trim_end_matches(['\\', '/']);
        if m_norm.is_empty() {
            continue;
        }
        // 受管目录带盘符直接前缀匹配；否则按「当前卷盘符 + 目录」拼出前缀
        let prefix = if m_norm.contains(':') {
            m_norm.to_string()
        } else {
            format!("{}\\{}", volume.trim_end_matches(['\\', ':']), m_norm)
        };
        let prefix = format!("{}\\", prefix.trim_end_matches(['\\', '/']));
        if ps.starts_with(&prefix) {
            return true;
        }
    }
    false
}

#[derive(Clone, Serialize)]
struct Hit {
    // frn/parent 字符串化（>2^53 精度问题，同 ChildRow）
    frn: String,
    parent: String,
    name: String,
    is_dir: bool,
    path: Option<String>,
    size: u64,
    mtime: u64,
}

// ---------- commands ----------

/// vol_id → 卷字母解析（"0"→D: 这类映射在 AppState.volumes 注册表）
fn vol_letter(volumes: &[(u8, String, i64)], vol: u8) -> Option<String> {
    volumes
        .iter()
        .find(|(v, _, _)| *v == vol)
        .map(|(_, root, _)| format!("{}:\\", root.trim_end_matches(['\\', ':'])))
}

/// WIN32_FILE_ATTRIBUTE_DATA 一次调用拿 size+mtime（比按路径逐个开句柄轻）
fn stat_path_size_mtime(path: &str) -> Option<(u64, u64)> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileAttributesExW(lpfilename: *const u16, infoid: u32, lpfileinformation: *mut std::ffi::c_void) -> i32;
    }
    const GET_FILEEX_INFO_LEVELS_STANDARD: u32 = 0;
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u8; 36]; // attrs@0, wtime@20..28, sizeHigh@28..32, sizeLow@32..36
    let ok = unsafe { GetFileAttributesExW(wide.as_ptr(), GET_FILEEX_INFO_LEVELS_STANDARD, buf.as_mut_ptr() as *mut _) };
    if ok == 0 {
        return None;
    }
    let hi = u32::from_le_bytes(buf[28..32].try_into().unwrap()) as u64;
    let lo = u32::from_le_bytes(buf[32..36].try_into().unwrap()) as u64;
    let ft = u64::from_le_bytes(buf[20..28].try_into().unwrap());
    let mtime = if ft >= 116_444_736_000_000_000 { (ft - 116_444_736_000_000_000) / 10_000_000 } else { 0 };
    Some((lo | (hi << 32), mtime))
}

/// size/mtime 惰性自愈：MFT 建库路线不带属性（size/mtime=0 入库），展示时当场
/// 按真实路径拉值回写库。只处理文件；单次调用带预算上限（调用方控制），
/// 真实文件已删除/不可达时保持 0（删除场景由 USN 增量另行处理）
fn heal_size_mtime(
    st: &store::Store,
    idx: &MemoryIndex,
    volumes: &[(u8, String, i64)],
    vol: u8,
    vid: i64,
    row: &mut store::Row,
) -> bool {
    if row.is_dir || (row.size > 0 && row.mtime > 0) {
        return false;
    }
    let Some(root) = volumes.iter().find(|(v, _, _)| *v == vol).map(|(_, r, _)| format!("{}:\\", r.trim_end_matches(['\\', ':']))) else {
        return false;
    };
    let Some(rel) = idx.path_of(vol, row.frn) else {
        return false;
    };
    let Some((size, mtime)) = stat_path_size_mtime(&format!("{root}{rel}")) else {
        return false;
    };
    row.size = size;
    row.mtime = mtime;
    let _ = st.upsert(vid, row);
    true
}

#[tauri::command]
fn search_files(state: State<'_, AppState>, query: String, limit: Option<usize>) -> Vec<Hit> {
    let volumes = state.volumes.lock().unwrap().clone();
    // FR-15：拆出过滤器与纯文本（纯文本走三路匹配，过滤器后置筛选）
    let parsed = search_syntax::parse(&query);
    // 过滤语义下超采样：先多取 3 倍候选，过滤后截到 limit（避免结果过少）
    let fetch = if parsed.filters.is_empty() { limit.unwrap_or(200) } else { limit.unwrap_or(200) * 3 };
    let (mut hits, _total) = state.idx.read().unwrap().search(&parsed.text, fetch);
    {
        let idx = state.idx.read().unwrap();
        let guard = state.store.lock().unwrap();
        let st = guard.as_ref();
        for h in hits.iter_mut() {
            // frn 格式 "vol:frn"（多卷复合标识，>2^53 精度安全）
            let (vs, fs) = h.frn.split_once(':').unwrap_or(("0", "0"));
            let vol = vs.parse::<u8>().unwrap_or(0);
            let frn = fs.parse::<u64>().unwrap_or(0);
            h.path = idx
                .path_of(vol, frn)
                .or_else(|| vol_letter(&volumes, vol).map(|_| String::new()))
                .map(|p| {
                    let prefix = vol_letter(&volumes, vol).unwrap_or_default();
                    format!("{prefix}{p}")
                });
            // size/mtime 从 SQLite 补（200 行 × 主键查询，毫秒级）；库值为 0 时当场
            // 按真实路径拉真实值并回写（MFT 建库路线不带属性，惰性自愈）
            if let Some(st) = st {
                let vid = volumes.iter().find(|(v, _, _)| *v == vol).map(|(_, _, id)| *id);
                if let Some(vid) = vid {
                    if let Ok(Some(mut row)) = st.get(vid, frn) {
                        if row.is_dir || (row.size > 0 && row.mtime > 0) {
                            h.size = row.size;
                            h.mtime = row.mtime;
                        } else {
                            heal_size_mtime(st, &idx, &volumes, vol, vid, &mut row);
                            h.size = row.size;
                            h.mtime = row.mtime;
                        }
                    }
                }
            }
        }
    }
    // FR-15：过滤器后置筛选（size/mtime 已补齐；ext 从文件名取）
    if !parsed.filters.is_empty() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        hits.retain(|h| {
            search_syntax::matches(
                &parsed.filters,
                &h.name,
                h.size,
                h.mtime,
                now,
            )
        });
        hits.truncate(limit.unwrap_or(200));
    }
    hits
}

#[derive(Serialize)]
struct ChildRow {
    // 合成 FRN 带 0x8000_0000_0000_0000 高位，超 JS Number 安全整数（2^53）——
    // JSON number 传输会精度丢失导致子项查询变形（「目录显示空」真凶），一律字符串化
    frn: String,
    parent: String,
    name: String,
    is_dir: bool,
    size: u64,
    mtime: u64,
    items: Option<i64>, // 目录直接子项数（文件为 None）
}

/// 解析 "vol:frn" 复合标识 → (vol_id, sqlite_vid, frn)
#[allow(non_snake_case)]
fn data_dir_local() -> std::path::PathBuf {
    dirs::data_local_dir().map(|d| d.join("filemanager")).unwrap_or_default()
}

fn parse_vol_frn(state: &State<'_, AppState>, s: &str) -> Result<(u8, i64, u64), String> {
    let (vs, fs) = s
        .split_once(':')
        .ok_or_else(|| format!("FRN 格式应为 vol:frn：{s}"))?;
    let vol = vs.parse::<u8>().map_err(|_| format!("非法卷号：{s}"))?;
    let frn = fs.parse::<u64>().map_err(|_| format!("非法 FRN：{s}"))?;
    let vid = state
        .volumes
        .lock()
        .unwrap()
        .iter()
        .find(|(v, _, _)| *v == vol)
        .map(|(_, _, id)| *id)
        .ok_or_else(|| format!("卷 {vol} 未注册"))?;
    Ok((vol, vid, frn))
}

#[tauri::command]
fn list_children(state: State<'_, AppState>, parent_frn: String) -> Result<Vec<ChildRow>, String> {
    let (vol, vid, pf) = parse_vol_frn(&state, &parent_frn)?;
    let volumes = state.volumes.lock().unwrap().clone();
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    let idx = state.idx.read().unwrap();
    st.list_children_counts(vid, pf)
        .map(|rows| {
            rows.into_iter()
                .map(|(mut r, cnt)| {
                    // 目录页同样惰性自愈（每页 ≤ 数百行，未 heal 的行只查一次盘）
                    if !r.is_dir && (r.size == 0 || r.mtime == 0) {
                        heal_size_mtime(st, &idx, &volumes, vol, vid, &mut r);
                    }
                    ChildRow {
                        frn: format!("{}:{}", vol, r.frn),
                        parent: format!("{}:{}", vol, r.parent_frn),
                        name: r.name,
                        is_dir: r.is_dir,
                        size: r.size,
                        mtime: r.mtime,
                        items: if r.is_dir { cnt } else { None },
                    }
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn path_of(state: State<'_, AppState>, frn: String) -> Result<String, String> {
    let (vol, _vid, f) = parse_vol_frn(&state, &frn)?;
    let volumes = state.volumes.lock().unwrap().clone();
    let prefix = vol_letter(&volumes, vol).unwrap_or_default();
    state
        .idx
        .read()
        .unwrap()
        .path_of(vol, f)
        .map(|p| format!("{prefix}{p}"))
        .ok_or_else(|| format!("FRN {frn} 不在内存索引中"))
}

/// 路径 → 卷：按盘字母查注册表（"D:\x" → vol_id）
fn vol_by_path(volumes: &[(u8, String, i64)], path: &str) -> Option<(u8, i64, String)> {
    let letter = path.split(['\\', '/', ':']).find(|s| !s.is_empty())?.to_ascii_uppercase();
    volumes
        .iter()
        .find(|(_, r, _)| r.trim_end_matches(['\\', ':']).eq_ignore_ascii_case(&letter))
        .map(|(v, r, id)| (*v, *id, r.clone()))
}

#[tauri::command]
fn resolve_path(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let volumes = state.volumes.lock().unwrap().clone();
    let (vol, vid, root) = vol_by_path(&volumes, &path).ok_or_else(|| format!("卷未注册：{path}"))?;
    let store = state.store.lock().unwrap();
    let st = store.as_ref().ok_or("索引库未就绪（请先建库）")?;
    st.frn_by_path(vid, &root, &path)
        .map_err(|e| format!("路径查询失败：{e}"))?
        .map(|f| format!("{vol}:{f}"))
        .ok_or_else(|| format!("路径不在索引中：{path}（是否已建库？目录是否存在？）"))
}

#[derive(Serialize)]
struct PathChainSeg {
    frn: String,
    name: String,
}

/// 整链解析：返回路径每一级的 FRN+名称（资源管理器式路径条的回跳数据）
#[tauri::command]
fn resolve_path_chain(state: State<'_, AppState>, path: String) -> Result<Vec<PathChainSeg>, String> {
    let volumes = state.volumes.lock().unwrap().clone();
    let (vol, vid, root) = vol_by_path(&volumes, &path).ok_or_else(|| format!("卷未注册：{path}"))?;
    let store = state.store.lock().unwrap();
    let st = store.as_ref().ok_or("索引库未就绪（请先建库）")?;
    let chain = st
        .path_chain(vid, &root, &path)
        .map_err(|e| format!("路径查询失败：{e}"))?;
    if chain.is_empty() {
        return Err(format!("路径不在索引中：{path}"));
    }
    Ok(chain
        .into_iter()
        .map(|s| PathChainSeg { frn: format!("{vol}:{}", s.frn), name: s.name })
        .collect())
}

#[derive(Serialize)]
struct IndexStatus {
    indexed: usize,
    db_rows: i64,
    volume: String,
    listening: bool,
    volumes: Vec<VolStatus>,
    process_ws_mb: f64,
    last_rebuild: Option<LastRebuildInfo>,
}

#[derive(Serialize)]
struct VolStatus {
    vol: u8,
    root: String,
    rows: i64,
}

/// 上次全量建库的元信息（顶栏/状态栏显示；落盘 {db}.lastbuild.json，重启后仍在）
#[derive(Serialize, Deserialize, Clone)]
struct LastRebuildInfo {
    count: usize,
    seconds: f64,
    route: String,
    finished_at: u64,
}

fn read_last_rebuild(db_path: &str) -> Option<LastRebuildInfo> {
    let s = std::fs::read_to_string(format!("{db_path}.lastbuild.json")).ok()?;
    serde_json::from_str(s.trim_start_matches('\u{FEFF}').trim()).ok()
}

/// 进程工作集（MB）——顶栏「内存 xxxMB」的真实来源（此前是原型写死的 612MB）
fn process_ws_mb() -> f64 {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_non_paged: usize,
        quota_non_paged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
    }
    unsafe {
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set: 0,
            working_set: 0,
            quota_peak_paged: 0,
            quota_paged: 0,
            quota_peak_non_paged: 0,
            quota_non_paged: 0,
            pagefile: 0,
            peak_pagefile: 0,
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            return pmc.working_set as f64 / (1024.0 * 1024.0);
        }
    }
    0.0
}

/// 轻量状态：免全表 COUNT（749 万行的 WHERE COUNT 太重，不能进 2s 轮询）
#[derive(Serialize)]
struct IndexStatusLite {
    indexed: usize,
    listening: bool,
    process_ws_mb: f64,
    rebuilding: bool,
    last_rebuild: Option<LastRebuildInfo>,
}

#[tauri::command]
fn index_status_lite(state: State<'_, AppState>, listening: State<'_, Listening>) -> IndexStatusLite {
    IndexStatusLite {
        indexed: state.idx.read().unwrap().entries.len(),
        listening: listening.0.load(Ordering::Relaxed),
        process_ws_mb: process_ws_mb(),
        rebuilding: REBUILDING.load(Ordering::Relaxed),
        last_rebuild: read_last_rebuild(&state.db_path.lock().unwrap().clone()),
    }
}

#[tauri::command]
fn stats_top_files(
    state: State<'_, AppState>,
    volume: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<StatsFileDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    let vid = match &volume {
        Some(v) => {
            let vols = state.volumes.lock().unwrap();
            vols.iter().find(|(_, root, _)| root == v).map(|(_, _, vid)| *vid)
        }
        None => None,
    };
    let rows = st
        .top_files(vid, limit.unwrap_or(50))
        .map_err(|e| e.to_string())?;
    let vols = state.volumes.lock().unwrap();
    Ok(rows
        .into_iter()
        .map(|(r, vid)| {
            let (vol, root) = vols
                .iter()
                .find(|(_, _, v)| *v == vid)
                .map(|(v, r, _)| (*v, r.clone()))
                .unwrap_or((0u8, String::new()));
            StatsFileDto {
                frn: format!("{}:{}", vol, r.frn),
                path: None,
                name: r.name,
                size: r.size,
                mtime: r.mtime,
                root,
            }
        })
        .collect())
}

#[derive(Serialize)]
struct StatsFileDto {
    frn: String,
    path: Option<String>,
    name: String,
    size: u64,
    mtime: u64,
    root: String,
}

#[derive(Serialize)]
struct VolumeStatDto {
    vol: u8,
    root: String,
    total_size: u64,
    files: i64,
    dirs: i64,
}

#[tauri::command]
fn stats_volumes(state: State<'_, AppState>) -> Result<Vec<VolumeStatDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    let stats = st.volume_stats().map_err(|e| e.to_string())?;
    let vols = state.volumes.lock().unwrap();
    Ok(stats
        .into_iter()
        .map(|(vid, total, files, dirs)| {
            let (vol, root) = vols
                .iter()
                .find(|(_, _, v)| *v == vid)
                .map(|(v, r, _)| (*v, r.clone()))
                .unwrap_or((0, String::new()));
            VolumeStatDto { vol, root, total_size: total, files, dirs }
        })
        .collect())
}

#[derive(Serialize)]
struct ExtStatDto {
    ext: String,
    total_size: u64,
    count: i64,
}

#[tauri::command]
fn stats_exts(state: State<'_, AppState>, limit: Option<u32>) -> Result<Vec<ExtStatDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    Ok(st
        .ext_stats(limit.unwrap_or(20))
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(ext, total, cnt)| ExtStatDto { ext, total_size: total, count: cnt })
        .collect())
}

#[tauri::command]
fn index_status(state: State<'_, AppState>, listening: State<'_, Listening>) -> IndexStatus {
    let volumes = state.volumes.lock().unwrap().clone();
    let mut db_rows = 0i64;
    let mut vol_status = Vec::new();
    {
        let guard = state.store.lock().unwrap();
        if let Some(st) = guard.as_ref() {
            for (vol, root, vid) in &volumes {
                let rows = st.count(*vid).unwrap_or(-1);
                db_rows += rows;
                vol_status.push(VolStatus { vol: *vol, root: root.clone(), rows });
            }
        }
    }
    let db_path = state.db_path.lock().unwrap().clone();
    IndexStatus {
        indexed: state.idx.read().unwrap().entries.len(),
        db_rows,
        volume: state.volume.lock().unwrap().clone(),
        listening: listening.0.load(Ordering::Relaxed),
        volumes: vol_status,
        process_ws_mb: process_ws_mb(),
        last_rebuild: read_last_rebuild(&db_path),
    }
}

struct Listening(pub Arc<std::sync::atomic::AtomicBool>);

// ---------- 版本管理（T6）：commands + 自动快照消费线程 ----------

#[tauri::command]
fn version_list_snapshots(state: State<'_, AppState>) -> Result<Vec<versioning::SnapshotInfo>, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    v.list_snapshots().map_err(|e| e.to_string())
}

#[tauri::command]
fn version_file_history(state: State<'_, AppState>, abs_path: String) -> Result<Vec<versioning::VersionInfo>, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    v.file_history(&abs_path).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct FileGroupDto {
    abs_path: String,
    version_count: i64,
    latest_at: u64,
    latest_size: u64,
    latest_hash: String,
}

#[tauri::command]
fn version_list_files(state: State<'_, AppState>, limit: Option<usize>) -> Result<Vec<FileGroupDto>, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    Ok(v.list_files(limit.unwrap_or(200))
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|g| FileGroupDto {
            abs_path: g.abs_path,
            version_count: g.version_count,
            latest_at: g.latest_at,
            latest_size: g.latest_size,
            latest_hash: g.latest_hash,
        })
        .collect())
}

#[derive(serde::Serialize)]
struct SnapReportDto {
    snapshot_id: i64,
    captured: usize,
    skipped: usize,
    new_blobs: usize,
    reused_blobs: usize,
    total_bytes: u64,
    seconds: f64,
}

/// 立即快照（手动触发）。paths 为绝对路径数组（文件或目录）。
#[tauri::command]
fn version_snapshot_now(state: State<'_, AppState>, paths: Vec<String>) -> Result<SnapReportDto, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    let volume = state.volume.lock().unwrap().clone();
    let root = format!("{}\\", volume.trim_end_matches(['\\', ':']));
    let pbs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let root_path = PathBuf::from(&root);
    let rep = v
        .snapshot(&root_path, &pbs, "manual", &|_p| None)
        .map_err(|e| e.to_string())?;
    app_log(&format!("version: manual snapshot #{} captured={} skipped={}", rep.snapshot_id, rep.captured, rep.skipped));
    Ok(SnapReportDto {
        snapshot_id: rep.snapshot_id,
        captured: rep.captured,
        skipped: rep.skipped,
        new_blobs: rep.new_blobs,
        reused_blobs: rep.reused_blobs,
        total_bytes: rep.total_bytes,
        seconds: rep.seconds,
    })
}

#[tauri::command]
fn version_restore(state: State<'_, AppState>, version_id: i64, target: String) -> Result<String, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    let volume = state.volume.lock().unwrap().clone();
    let root = PathBuf::from(format!("{}\\", volume.trim_end_matches(['\\', ':'])));
    let tp = PathBuf::from(&target);
    let restored = v
        .restore(&root, version_id, &tp, &|_p| None)
        .map_err(|e| e)?;
    app_log(&format!("version: restored v{version_id} -> {}", restored.display()));
    Ok(restored.to_string_lossy().to_string())
}

#[tauri::command]
fn version_gc(state: State<'_, AppState>, dry_run: bool) -> Result<versioning::GcPreview, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    v.gc(dry_run).map_err(|e| e.to_string())
}

#[tauri::command]
fn version_diff(state: State<'_, AppState>, v1: i64, v2: i64) -> Result<Vec<String>, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    v.diff_versions(v1, v2).map_err(|e| e)
}

#[derive(serde::Serialize)]
struct VersionStats {
    snapshots: i64,
    blobs: i64,
    bytes: i64,
    root: String,
    managed_dirs: Vec<String>,
}

#[tauri::command]
fn version_stats(state: State<'_, AppState>) -> Result<VersionStats, String> {
    let guard = state.versions.lock().unwrap();
    let v = guard.as_ref().ok_or("快照库未就绪")?;
    let (snapshots, blobs, bytes) = v.stats().map_err(|e| e.to_string())?;
    Ok(VersionStats {
        snapshots,
        blobs,
        bytes,
        root: state.versions_root.lock().unwrap().clone(),
        managed_dirs: state.managed_dirs.lock().unwrap().clone(),
    })
}

// ---------- FR-16 排除规则 ----------

/// 通配符匹配（仅支持前缀 * 与后缀 *：*.tmp、$RECYCLE.BIN* 等，够用且 O(n)）
fn rule_match_ex(pattern: &str, text: &str) -> bool {
    let p = pattern.trim();
    if let Some(prefix) = p.strip_prefix('*') {
        return text.to_lowercase().ends_with(&prefix.to_lowercase());
    }
    if let Some(suffix) = p.strip_suffix('*') {
        return text.to_lowercase().starts_with(&suffix.to_lowercase());
    }
    text.eq_ignore_ascii_case(p)
}

/// 通配符匹配（仅支持前缀 * 与后缀 *：*.tmp、$RECYCLE.BIN* 等，够用且 O(n)）
fn wildcard_match(pattern: &str, text: &str) -> bool {
    if let Some(prefix) = pattern.strip_prefix('*') {
        return text.to_lowercase().ends_with(&prefix.to_lowercase());
    }
    if let Some(suffix) = pattern.strip_suffix('*') {
        return text.to_lowercase().starts_with(&suffix.to_lowercase());
    }
    text.eq_ignore_ascii_case(pattern)
}

/// 路径是否命中排除规则：目录前缀（含 : 或 \ 视为路径规则）或名称通配符
fn path_excluded(excludes: &[String], path: &str) -> bool {
    let p_norm = path.trim_end_matches(['\\', '/']);
    let name = p_norm.rsplit(['\\', '/']).next().unwrap_or(p_norm);
    for rule in excludes {
        let r = rule.trim();
        if r.is_empty() {
            continue;
        }
        if r.contains(':') || r.contains('\\') {
            // 路径规则：前缀匹配（排除整个子树）
            let rn = r.trim_end_matches(['\\', '/']);
            if p_norm.eq_ignore_ascii_case(rn) || p_norm.to_lowercase().starts_with(&format!("{}\\", rn.to_lowercase())) {
                return true;
            }
        } else {
            // 名称/通配符规则：匹配文件名段
            if wildcard_match(r, name) {
                return true;
            }
        }
    }
    false
}

#[tauri::command]
/// 拼音检索开关（M2）：pinyin_search.json 持久化；改动需重建索引生效
fn pinyin_flag_path() -> String {
    format!(
        "{}\\filemanager\\pinyin_search.json",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    )
}
fn pinyin_enabled() -> bool {
    std::fs::read_to_string(pinyin_flag_path())
        .map(|s| s.trim() == "true")
        .unwrap_or(false)
}

#[tauri::command]
fn pinyin_get() -> bool {
    pinyin_enabled()
}

#[tauri::command]
fn pinyin_set(on: bool) -> Result<(), String> {
    let dir = std::path::Path::new(&pinyin_flag_path()).parent().unwrap().to_path_buf();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(pinyin_flag_path(), if on { "true" } else { "false" }).map_err(|e| e.to_string())
}

#[tauri::command]
fn excludes_get(state: State<'_, AppState>) -> Vec<String> {
    state.excludes.lock().unwrap().clone()
}

#[tauri::command]
fn excludes_set(state: State<'_, AppState>, rules: Vec<String>) -> Result<usize, String> {
    let cleaned: Vec<String> = rules
        .iter()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .collect();
    let n = cleaned.len();
    let json = serde_json::to_string(&cleaned).map_err(|e| e.to_string())?;
    *state.excludes.lock().unwrap() = cleaned;
    let cfg_path = format!(
        "{}\\filemanager\\excludes.json",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    );
    if let Some(dir) = std::path::Path::new(&cfg_path).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    std::fs::write(&cfg_path, json).map_err(|e| format!("配置写入失败：{e}"))?;
    Ok(n)
}

/// 设置页改受管目录：全量替换（前端 localStorage 持久 + 后端热更新）
#[tauri::command]
fn version_set_managed_dirs(state: State<'_, AppState>, dirs: Vec<String>) -> Result<usize, String> {
    let mut m = state.managed_dirs.lock().unwrap();
    *m = dirs.iter().filter(|d| !d.trim().is_empty()).cloned().collect();
    // 落盘（下次启动生效；提权进程读不到 setx 的环境变量，配置必须持久化）
    let cfg_path = format!(
        "{}\\filemanager\\managed_dirs.json",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    );
    if let Some(dir) = std::path::Path::new(&cfg_path).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    std::fs::write(&cfg_path, serde_json::to_string(&*m).map_err(|e| e.to_string())?).map_err(|e| format!("配置写入失败：{e}"))?;
    Ok(m.len())
}

// ---------- 去重（FR）：三阶段扫描 + 硬链接化 ----------

#[derive(serde::Serialize, serde::Deserialize)]
struct DupPathDto {
    path: String,
    size: u64,
    mtime: u64,
}

#[derive(serde::Serialize)]
struct DupGroupDto {
    hash: String,
    size: u64,
    waste_bytes: u64,
    paths: Vec<DupPathDto>,
}

/// 扫描重复文件。roots 为空 = 当前卷根（全卷扫描耗时长，前端应有预期提示）。
#[tauri::command]
fn dedupe_scan(state: State<'_, AppState>, roots: Vec<String>) -> Result<Vec<DupGroupDto>, String> {
    let volume = state.volume.lock().unwrap().clone();
    let vol_root = format!("{}\\", volume.trim_end_matches(['\\', ':']));
    let list: Vec<PathBuf> = if roots.is_empty() {
        vec![PathBuf::from(&vol_root)]
    } else {
        roots.iter().map(PathBuf::from).collect()
    };
    let rep = dedupe::scan(&list, &mut |_p, _n| {}).map_err(|e| format!("扫描失败：{e}"))?;
    app_log(&format!(
        "dedupe: scan {} files {} groups {:.1}s",
        rep.scanned,
        rep.groups.len(),
        rep.seconds
    ));
    Ok(rep
        .groups
        .iter()
        .map(|g| DupGroupDto {
            hash: g.hash.clone(),
            size: g.size,
            waste_bytes: g.size * (g.paths.len() as u64 - 1),
            paths: g
                .paths
                .iter()
                .map(|p| DupPathDto {
                    path: p.path.to_string_lossy().to_string(),
                    size: p.size,
                    mtime: p.mtime,
                })
                .collect(),
        })
        .collect())
}

#[derive(serde::Serialize)]
struct LinkResultDto {
    linked: Vec<String>,
    failed: Vec<(String, String)>,
}

/// 硬链接化一组：keep 保全源；dup 的 size/mtime 必须传扫描时的值（原地写防护基线）。
#[tauri::command]
fn dedupe_link_group(
    state: State<'_, AppState>,
    keep: DupPathDto,
    dups: Vec<DupPathDto>,
) -> Result<LinkResultDto, String> {
    let k = dedupe::DupPath {
        path: PathBuf::from(&keep.path),
        size: keep.size,
        mtime: keep.mtime,
    };
    let ds: Vec<dedupe::DupPath> = dups
        .iter()
        .map(|d| dedupe::DupPath {
            path: PathBuf::from(&d.path),
            size: d.size,
            mtime: d.mtime,
        })
        .collect();
    let r = dedupe::hardlink_group(&k, &ds);
    app_log(&format!(
        "dedupe: linked {} failed {} (keep={})",
        r.linked.len(),
        r.failed.len(),
        keep.path
    ));
    Ok(LinkResultDto {
        linked: r.linked,
        failed: r.failed,
    })
}

// ---------- USN 环境自诊断（FR-16）----------

#[derive(serde::Serialize)]
struct UsnProbeDto {
    name: String,
    ok: bool,
    last_error: u32,
}

#[derive(serde::Serialize)]
struct UsnDiagnosisDto {
    probes: Vec<UsnProbeDto>,
    read_open: bool,
    read_error: u32,
    fsutil_ok: bool,
    verdict: String,
}

/// 门禁指纹 + 降级通道可用性探测（良性 FSCTL 10/25 vs USN 系 36/44 逐个报告）
#[tauri::command]
fn usn_diagnose(state: State<'_, AppState>) -> Result<UsnDiagnosisDto, String> {
    let volume = state.volume.lock().unwrap().clone();
    let root = volume.trim_end_matches(['\\', ':']).to_string();
    let d = monitor::diagnose_usn(&root);
    app_log(&format!(
        "diagnose: verdict={} read_open={} fsutil_ok={}",
        d.verdict, d.read_open, d.fsutil_ok
    ));
    Ok(UsnDiagnosisDto {
        probes: d
            .probes
            .into_iter()
            .map(|p| UsnProbeDto { name: p.name.to_string(), ok: p.ok, last_error: p.last_error })
            .collect(),
        read_open: d.read_open,
        read_error: d.read_error,
        fsutil_ok: d.fsutil_ok,
        verdict: d.verdict.to_string(),
    })
}

/// 资源管理器定位文件（explorer /select）
#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开资源管理器失败：{e}"))
}

// ---- shell32 FFI：系统默认程序打开 / 移入回收站 ----
#[allow(non_snake_case)]
#[repr(C)]
struct SHFILEOPSTRUCTW {
    hwnd: *mut std::ffi::c_void,
    wFunc: u32,
    pFrom: *const u16,
    pTo: *const u16,
    fFlags: u16,
    fAnyOperationsAborted: i32,
    hNameMappings: *mut std::ffi::c_void,
    lpszProgressTitle: *const u16,
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: *mut std::ffi::c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
    fn SHFileOperationW(lp_file_op: *mut SHFILEOPSTRUCTW) -> i32;
}
const SW_SHOWNORMAL: i32 = 1;
const FO_DELETE: u32 = 3;
const FOF_SILENT: u16 = 0x4;
const FOF_NOCONFIRMATION: u16 = 0x10;
const FOF_ALLOWUNDO: u16 = 0x40;
const FOF_NOERRORUI: u16 = 0x400;

fn to_widez(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 用系统默认程序打开文件/目录（不存在时报错，索引可能滞后）
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    if path.is_empty() {
        return Err("路径为空".into());
    }
    if !std::path::Path::new(&path).exists() {
        return Err(format!("路径不存在（索引可能滞后）：{path}"));
    }
    let file = to_widez(&path);
    let op = to_widez("open");
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // 返回值 > 32 为成功；否则是 SE_ERR_*
    if (res as isize) <= 32 {
        Err(format!("打开失败（ShellExecuteW = {}）", res as isize))
    } else {
        Ok(())
    }
}

/// 删除并移入回收站（SHFileOperationW FOF_ALLOWUNDO；确认弹窗由前端负责）。
/// frn 提供时同步内存索引与 store（即时一致，不等 USN 事件）
#[tauri::command]
fn delete_to_trash(
    state: State<'_, AppState>,
    path: String,
    frn: Option<String>,
    is_dir: Option<bool>,
) -> Result<(), String> {
    if path.is_empty() {
        return Err("路径为空".into());
    }
    if !std::path::Path::new(&path).exists() {
        return Err(format!("路径不存在（可能已被删除）：{path}"));
    }
    let mut from: Vec<u16> = path.encode_utf16().collect();
    from.extend_from_slice(&[0, 0]); // pFrom 双 NUL 结尾
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: FOF_ALLOWUNDO | FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 {
        return Err(format!("移入回收站失败（错误码 {r}）"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("操作已中止".into());
    }
    // 索引同步：目录 → 递归移除子树（store 按父链删，内存索引墓碑化）。
    // frn 形如 "vol:frn"（多卷复合标识）
    let parsed = frn.as_ref().and_then(|s| parse_vol_frn(&state, s).ok());
    if let Some((vol, vid, f)) = parsed {
        let dir = is_dir.unwrap_or(false);
        {
            let guard = state.store.lock().unwrap();
            if let Some(st) = guard.as_ref() {
                if dir {
                    let _ = st.delete_subtree(vid, f);
                } else {
                    let _ = st.delete(vid, f);
                }
            }
        }
        if dir {
            let mut idx = state.idx.write().unwrap();
            remove_subtree(&mut idx, vol, f);
        } else {
            state.idx.write().unwrap().remove(vol, f);
        }
    }
    Ok(())
}

/// 递归移除内存索引子树（dfs parent 过滤；单子树通常很小；卷内闭合）
fn remove_subtree(idx: &mut MemoryIndex, vol: u8, root_frn: u64) {
    let mut stack = vec![root_frn];
    while let Some(f) = stack.pop() {
        let children: Vec<u64> = idx
            .entries
            .iter()
            .filter(|e| e.vol == vol && e.parent == f && e.frn != u64::MAX)
            .map(|e| e.frn)
            .collect();
        idx.remove(vol, f);
        stack.extend(children);
    }
}

/// 重命名（同目录内改名；frn 提供时同步内存索引与 store）
#[tauri::command]
fn rename_path(
    state: State<'_, AppState>,
    path: String,
    new_name: String,
    frn: Option<String>,
) -> Result<String, String> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err("名称不能为空".into());
    }
    if new_name
        .chars()
        .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err("名称不能包含 \\ / : * ? \" < > |".into());
    }
    if new_name.ends_with('.') || new_name.ends_with(' ') {
        return Err("名称不能以点或空格结尾".into());
    }
    let src = std::path::Path::new(&path);
    if !src.exists() {
        return Err(format!("路径不存在（可能已被删除）：{path}"));
    }
    let Some(parent) = src.parent() else {
        return Err("无法取得父目录".into());
    };
    let dst = parent.join(new_name);
    if dst.exists() {
        return Err(format!("同名项已存在：{new_name}"));
    }
    std::fs::rename(src, &dst).map_err(|e| format!("重命名失败：{e}"))?;
    // 索引同步（frn="vol:frn" 提供时）：store 改 name + 内存索引原地改名
    if let Some((vol, vid, f)) = frn.as_ref().and_then(|s| parse_vol_frn(&state, s).ok()) {
        {
            let guard = state.store.lock().unwrap();
            if let Some(st) = guard.as_ref() {
                if let Ok(Some(mut row)) = st.get(vid, f) {
                    row.name = new_name.to_string();
                    let _ = st.upsert(vid, &row);
                }
            }
        }
        let wide: Vec<u16> = new_name.encode_utf16().collect();
        state.idx.write().unwrap().rename(vol, f, &wide);
    }
    Ok(dst.to_string_lossy().to_string())
}

/// 自动快照消费线程：从队列取路径 → 受管目录最长前缀为快照根 → 单文件快照（trigger=auto）
fn spawn_snapshot_worker(app: AppHandle, rx: std::sync::mpsc::Receiver<PathBuf>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while let Ok(path) = rx.recv() {
            // 全程在锁内借用 Versions（Connection 非 Clone，不能搬走）
            let result: Result<Option<(i64, usize)>, String> = {
                let app_state = app.state::<AppState>();
                let guard = app_state.versions.lock().unwrap();
                let Some(v) = guard.as_ref() else { continue };
                let volume = app_state.volume.lock().unwrap().clone();
                let managed = app_state.managed_dirs.lock().unwrap().clone();
                let vol_root = format!("{}\\", volume.trim_end_matches(['\\', ':']));
                // 受管目录最长前缀匹配为快照根（rel_path 稳定性关键）；无匹配回退卷根
                let ps = path.to_string_lossy().to_string();
                let mut best: Option<String> = None;
                for m in &managed {
                    let m_norm = m.trim_end_matches(['\\', '/']);
                    if m_norm.is_empty() {
                        continue;
                    }
                    let prefix = if m_norm.contains(':') {
                        m_norm.to_string()
                    } else {
                        format!("{}\\{}", vol_root.trim_end_matches(['\\', ':']), m_norm)
                    };
                    if ps.starts_with(&format!("{}\\", prefix.trim_end_matches(['\\', '/']))) {
                        best = Some(match best.take() {
                            Some(b) if b.len() > prefix.len() => b,
                            _ => prefix,
                        });
                    }
                }
                let snap_root = PathBuf::from(best.unwrap_or_else(|| vol_root.clone()));
                v.snapshot(&snap_root, &[path.clone()], "auto", &|_p| None)
                    .map(|rep| {
                        if rep.captured > 0 {
                            Some((rep.snapshot_id, rep.captured))
                        } else {
                            None
                        }
                    })
                    .map_err(|e| e.to_string())
            };
            match result {
                Ok(Some((sid, captured))) => {
                    app_log(&format!("version: auto snapshot #{sid} captured={captured} ({})", path.display()));
                    let _ = app.emit("fs://version-auto", serde_json::json!({
                        "snapshotId": sid,
                        "captured": captured,
                        "path": path.to_string_lossy(),
                    }));
                }
                Ok(None) => {
                    // 全跳过（被占用/已消失）：落诊断日志（静默吞掉会无法定位钩子问题）
                    app_log(&format!("version: auto snapshot captured=0 ({})", path.display()));
                }
                Err(e) => app_log(&format!("version: auto snapshot failed: {e}")),
            }
        }
    })
}


// ---------- 日志工具（本地文件，验收与排障用） ----------

fn chrono_like_now() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    // UTC+8 简化处理（本地验收用）
    let (h, m, s) = ((secs / 3600 + 8) % 24, (secs / 60) % 60, secs % 60);
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn app_log(msg: &str) {
    let log_path = format!(
        "{}\\filemanager\\app.log",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    );
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "[{}] {}", chrono_like_now(), msg);
    }
}

// ---------- 全量建库（T5.1）：ENUM 优先/降级遍历，后台线程 + 进度事件 ----------

#[tauri::command]
fn rebuild_index(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let db_path = state.db_path.lock().unwrap().clone();
    let volumes = state.volumes.lock().unwrap().clone();
    // FR-16 排除规则快照在 spawn 前取（State<'_> 不能跨线程借用）
    let excludes_snapshot = state.excludes.lock().unwrap().clone();
    if volumes.is_empty() {
        return Err("无已注册卷（启动异常）".into());
    }
    // 防重入：已在建库时直接拒绝（前端按钮置灰由 busy 事件控制）
    if REBUILDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("建库已在进行中".into());
    }
    let apph = app.clone();
    std::thread::spawn(move || {
        let emit_ok = |ev: &str, v: serde_json::Value| {
            // 事件推送失败静默（应用关闭时 emit 会报错，不能让它 panic 在后台线程）
            let _ = apph.emit(ev, v);
        };
        emit_ok("fs://rebuild-busy", serde_json::json!(true));
        app_log("rebuild: started");
        let t0 = Instant::now();
        let tmp_db = format!("{db_path}.building");
        let _ = std::fs::remove_file(&tmp_db);
        let store = match Store::open(&tmp_db) {
            Ok(s) => s,
            Err(e) => {
                REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                app_log(&format!("rebuild: tmp db open failed err={e}"));
                emit_ok("fs://rebuild-error", serde_json::json!(format!("临时 DB 打开失败：{e}")));
                return;
            }
        };
        app_log("rebuild: tmp db opened");
        // 多卷：tmp 库内为全部卷分配 vid（building 库的 volumes 表是新建的，vid 与主库无关）
        let mut tmp_vids: Vec<(u8, String, i64)> = Vec::new();
        for (vol_id, root, _) in &volumes {
            match store.ensure_volume(root) {
                Ok(vid) => tmp_vids.push((*vol_id, root.clone(), vid)),
                Err(e) => {
                    REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                    app_log(&format!("rebuild: ensure volume {root} failed: {e}"));
                    emit_ok("fs://rebuild-error", serde_json::json!(format!("卷 {root} 注册失败：{e}")));
                    return;
                }
            }
        }
        // 线程内私有索引（不在建库过程中触碰主状态锁——16:10 BEX64 崩溃根因：
        // 建库线程与监听线程/前端 invoke 竞争 RwLock/Mutex，panicked 后 fail-fast）
        let mut new_idx = MemoryIndex::new();
        let py_on = pinyin_enabled();
        new_idx.set_pinyin(py_on);
        if py_on {
            app_log("rebuild: pinyin index ON");
        }
        let mut rows_buf: Vec<store::Row> = Vec::with_capacity(50_000);
        let mut grand = 0usize;
        let mut route_used = "walk".to_string();
        for (vol_id, root, vid) in &tmp_vids {
            // 当前卷 vid 供闭包与卷边界 flush 共用（rows_buf 决不能带上一卷的 vid 落库）
            let mut cur_vid = *vid;
            let vol_root = format!("{}\\", root.trim_end_matches(['\\', ':']));
            let r = monitor::build_inventory(
                &vol_root,
                &excludes_snapshot,
                |row| {
                    let wide: Vec<u16> = row.name.encode_utf16().collect();
                    new_idx.add(*vol_id, row.frn, row.parent_frn, &wide, row.is_dir);
                    rows_buf.push(store::Row {
                        frn: row.frn,
                        parent_frn: row.parent_frn,
                        name: row.name,
                        is_dir: row.is_dir,
                        size: row.size,
                        mtime: row.mtime,
                    });
                    if rows_buf.len() >= 50_000 {
                        let _ = store.bulk_insert(cur_vid, &rows_buf, 10_000);
                        rows_buf.clear();
                    }
                },
                &mut |n, msg| {
                    emit_ok("fs://rebuild-progress", serde_json::json!({ "count": n, "message": format!("[{root}] {msg}") }));
                },
            );
            // 卷边界 flush：残留行属于刚跑完的这卷（此前残留被灌进下一卷的 vid，
            // 实证：D: 整 700,000 行 + 尾部 728 行串到 C:，检索/浏览按 vid 查号错行）
            if !rows_buf.is_empty() {
                let _ = store.bulk_insert(cur_vid, &rows_buf, 10_000);
                rows_buf.clear();
            }
            match r {
                Ok((rt, n)) => {
                    route_used = rt.clone();
                    grand += n;
                    app_log(&format!("rebuild: volume {root} done n={n} route={rt}"));
                }
                Err(e) => {
                    REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                    app_log(&format!("rebuild: volume {root} failed: {e}"));
                    emit_ok("fs://rebuild-error", serde_json::json!(format!("卷 {root} 建库失败：{e}")));
                    return;
                }
            }
        }
        if !rows_buf.is_empty() {
            let last_vid = tmp_vids.last().map(|(_, _, v)| *v).unwrap_or(0);
            let _ = store.bulk_insert(last_vid, &rows_buf, 10_000);
        }
        app_log(&format!("rebuild: all volumes done n={grand}, finalizing index"));
        new_idx.finalize();
        app_log("rebuild: finalize done, swapping state");
        // 正确顺序：tmp 连接自己持有 building 文件——必须先关闭它才能 rename。
        // ① state 槽放一个「无库」占位（检索短暂走内存索引），②drop 新旧两个连接，
        // ③rename 原子换名，④重开改名后的主库装回 state
        let mut new_store_path;
        {
            let app_state = apph.state::<AppState>();
            *app_state.idx.write().unwrap() = new_idx;
            let mut slot = app_state.store.lock().unwrap();
            let _old = slot.take(); // 立即 drop 旧主库连接
            new_store_path = tmp_db.clone();
            // store（新连接）不装回——先让 rename 跑完，见下方重开逻辑
        }
        drop(store); // 释放 building 文件句柄（rename 的前提）
        app_log("rebuild: old+tmp conns dropped, renaming db files");
        // 让位式换库：任何环节失败都不丢数据（rename 对被占用文件合法，句柄跟随；
        // 此前「先删后改名」在 rename 失败时把主库删成了中间态）
        let mut replaced = false;
        let old_path = format!("{db_path}.old");
        let _ = std::fs::remove_file(&old_path);
        if std::fs::rename(&db_path, &old_path).is_ok() {
            if std::fs::rename(&tmp_db, &db_path).is_ok() {
                replaced = true;
                let _ = std::fs::remove_file(&old_path);
                for suffix in ["-wal", "-shm"] {
                    let _ = std::fs::remove_file(format!("{old_path}{suffix}"));
                    let _ = std::fs::remove_file(format!("{tmp_db}{suffix}"));
                }
            } else {
                // 主库已让位但新库没就位：把主库换回来，主库数据不丢
                let _ = std::fs::rename(&old_path, &db_path);
            }
        }
        if replaced {
            // 清理陈旧 done 标记（本次已成功上位；残留会让下次冷启动误 rescue 空壳库）
            let _ = std::fs::remove_file(&format!("{tmp_db}.done"));
            for suffix in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{old_path}{suffix}"));
                let _ = std::fs::remove_file(format!("{tmp_db}{suffix}"));
            }
            new_store_path = db_path.clone();
        } else {
            // 让位失败（旧主库仍被本进程外句柄占用等）：building 完整，写 done 标记由下次启动接管
            std::fs::write(&format!("{tmp_db}.done"), b"done").ok();
            app_log("rebuild: WARNING rename failed, done-marker written (cold-start rescue will pick it up)");
            new_store_path = tmp_db.clone(); // 本次进程内继续用 building 库
        }
        // 重开数据库装回 state + 重新映射卷注册表（新库 vid 可能变化，监听线程动态解析）
        match Store::open(&new_store_path) {
            Ok(st) => {
                let mut fresh = Vec::new();
                for (vol_id, root, _) in &volumes {
                    if let Ok(vid) = st.ensure_volume(root) {
                        fresh.push((*vol_id, root.clone(), vid));
                    }
                }
                *apph.state::<AppState>().volumes.lock().unwrap() = fresh;
                apph.state::<AppState>().store.lock().unwrap().replace(st);
            }
            Err(e) => app_log(&format!("rebuild: reopen db failed err={e}")),
        }
        app_log(&format!("rebuild: db replaced={replaced}, total {:.1}s", t0.elapsed().as_secs_f64()));
        let secs = t0.elapsed().as_secs_f64();
        // 上次建库元信息落盘（done 事件发出前写，前端事件与轮询两路都拿得到）
        let info = LastRebuildInfo {
            count: grand,
            seconds: secs,
            route: route_used.clone(),
            finished_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        };
        let _ = std::fs::write(
            format!("{db_path}.lastbuild.json"),
            serde_json::to_string(&info).unwrap_or_default(),
        );
        emit_ok(
            "fs://rebuild-done",
            serde_json::json!({ "count": info.count, "seconds": info.seconds, "route": info.route }),
        );
        app_log("rebuild: done event emitted");
    });
    Ok("建库已启动".into())
}

static REBUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------- 监听线程：fsutil-fallback 拿游标 → READ 循环 → 变更推事件 + 更新索引 ----------

fn spawn_monitor(
    app: AppHandle,
    vol_id: u8,
    volume_vid: i64,
    volume: String,
    saved_cursor: Option<(u64, u64)>,
) -> std::thread::JoinHandle<()> {
    // 只剥反斜杠不剥冒号：monitor::open_volume 拼 \\.\{root}，"D" 会变成非法的 \\.\D（err=2）
    let root = volume.trim_end_matches('\\').to_string();
    std::thread::spawn(move || {
        let h = match monitor::open_volume(&root) {
            Ok(h) => h,
            Err(e) => {
                app_log(&format!("monitor: open volume {root} failed err={e}（需要管理员）"));
                let _ = app.emit("fs://monitor-error", format!("打开卷 {root} 失败 err={e}（需要管理员）"));
                return;
            }
        };
        let mut js = match monitor::query_journal(h, &root) {
            Ok(mut js) => {
                // DB 游标优先（上次实时消费到的位点）：query_journal 给的是 journal 当前头部，
                // 直接用会重放上次退出以来的全部积压；两者取较新者，游标异常（journal 删除/重建）时回退头部
                if let Some((jid, usn)) = saved_cursor {
                    if jid == js.journal_id && usn > js.next_usn {
                        js.next_usn = usn;
                    }
                }
                js
            }
            Err(e) => {
                app_log(&format!("monitor: QUERY failed err={e}"));
                let _ = app.emit("fs://monitor-error", format!("QUERY 失败 err={e}"));
                return;
            }
        };
        app_log(&format!("monitor: started journal=0x{:x} next_usn={}", js.journal_id, js.next_usn));
        let _ = app.emit(
            "fs://monitor-ready",
            format!("监听已启动 journal=0x{:x}", js.journal_id),
        );
        let mut js = js;
        loop {
            match monitor::read_changes(h, &js, 500) {
                Ok((changes, next_usn)) => {
                    js.next_usn = next_usn;
                    if !changes.is_empty() {
                        // FR-16：排除规则快照（监听线程持有）——排除路径的变更不进索引/不落库
                        let app_state = app.state::<AppState>();
                        let excludes_snap = app_state.excludes.lock().unwrap().clone();
                        let changes: Vec<Change> = {
                            let idx = app_state.idx.read().unwrap();
                            changes
                                .into_iter()
                                .filter(|c| {
                                    let (frn, parent, name) = match c {
                                        Change::Created { frn, parent, name, .. }
                                        | Change::Renamed { frn, parent, new: name, .. }
                                        | Change::Modified { frn, parent, name, .. } => (*frn, *parent, name.clone()),
                                        Change::Deleted { frn, parent, name, .. } => (*frn, *parent, name.clone()),
                                        Change::JournalWrap => return false,
                                    };
                                    // 名称规则直接判；路径规则用父链重建（父在索引则可拼）
                                    let name_hit = excludes_snap.iter().any(|r| {
                                        let r = r.trim();
                                        !r.contains(':') && !r.contains('\\') && rule_match_ex(r, &name)
                                    });
                                    if name_hit {
                                        return false;
                                    }
                                    if let Some(pp) = idx.path_of(vol_id, parent) {
                                        let full = format!("{}\\{}", pp, name);
                                        let path_hit = excludes_snap
                                            .iter()
                                            .any(|r| {
                                                let r = r.trim();
                                                (r.contains(':') || r.contains('\\')) && rule_match_ex(r, &full)
                                            });
                                        if path_hit {
                                            return false;
                                        }
                                    }
                                    true
                                })
                                .collect()
                        };
                        if changes.is_empty() {
                            // 全被过滤也要推进游标
                            let guard = app_state.store.lock().unwrap();
                            if let Some(st) = guard.as_ref() {
                                let _ = st.set_cursor(volume_vid, js.journal_id, js.next_usn);
                            }
                            std::thread::sleep(std::time::Duration::from_millis(300));
                            continue;
                        }
                        // 建库期间跳过内存索引更新（避免与建库线程的完成交换锁竞争；
                        // 建库完成时索引已含当时快照，期间的变更由下一轮全量或增量补偿）
                        if !REBUILDING.load(Ordering::SeqCst) {
                            {
                                let app_state = app.state::<AppState>();
                                let mut idx = app_state.idx.write().unwrap();
                                let mi = &mut *idx;
                                let mut rebuilt = std::mem::take(mi);
                                for c in &changes {
                                    match c {
                                        Change::Created { frn, parent, name, is_dir }
                                        | Change::Renamed { frn, parent, new: name, is_dir, .. } => {
                                            let wide: Vec<u16> = name.encode_utf16().collect();
                                            rebuilt.add(vol_id, *frn, *parent, &wide, *is_dir);
                                        }
                                        Change::Deleted { frn, .. } => {
                                            rebuilt.remove(vol_id, *frn);
                                        }
                                        _ => {}
                                    }
                                }
                                rebuilt.finalize();
                                *mi = rebuilt;
                            }
                            // 同步 SQLite（浏览页数据源，本卷）+ 持久化游标：
                            // Created/Renamed/Modified → upsert（size/mtime 惰性：USN 记录不带，
                            // 检索页已做「显示时查缺补漏」，此处 0 不影响正确性）
                            {
                                let app_state = app.state::<AppState>();
                                let guard = app_state.store.lock().unwrap();
                                if let Some(st) = guard.as_ref() {
                                    for c in &changes {
                                        match c {
                                            Change::Created { frn, parent, name, is_dir }
                                            | Change::Renamed { frn, parent, new: name, is_dir, .. } => {
                                                // 新建/改名：先以 0 值落位（USN 记录不带 size/mtime），
                                                // Modified 事件或下次建库补齐
                                                let _ = st.upsert(volume_vid, &store::Row {
                                                    frn: *frn,
                                                    parent_frn: *parent,
                                                    name: name.clone(),
                                                    is_dir: *is_dir,
                                                    size: 0,
                                                    mtime: 0,
                                                });
                                            }
                                            Change::Modified { frn, .. } => {
                                                // 内容修改：mtime 置当前（size 未知则拉真实值，失败保留 0）
                                                if let Ok(Some(mut row)) = st.get(volume_vid, *frn) {
                                                    row.mtime = std::time::SystemTime::now()
                                                        .duration_since(std::time::UNIX_EPOCH)
                                                        .map(|d| d.as_secs())
                                                        .unwrap_or(0);
                                                    let _ = st.upsert(volume_vid, &row);
                                                }
                                            }
                                            Change::Deleted { frn, .. } => {
                                                let _ = st.delete(volume_vid, *frn);
                                            }
                                            Change::JournalWrap => {}
                                        }
                                    }
                                }
                            }
                            // 持久化游标（本卷；建库期间不写主 DB 游标，避免锁竞争）
                            if let Some(st) = app.state::<AppState>().store.lock().unwrap().as_ref() {
                                let _ = st.set_cursor(volume_vid, js.journal_id, js.next_usn);
                            }
                            // 自动快照钩子（T6）：Modified × 受管目录 × 500ms 防抖 → 独立线程
                            {
                                let app_state = app.state::<AppState>();
                                let managed = app_state.managed_dirs.lock().unwrap().clone();
                                if !managed.is_empty() {
                                    let volume = app_state.volume.lock().unwrap().clone();
                                    let vol_prefix = format!("{}\\", volume.trim_end_matches(['\\', ':']));
                                    // 诊断：每批变更类型统计（定位钩子断点用—— Modified 是否真的到达）
                                    let mut n_mod = 0usize;
                                    let mut n_created = 0usize;
                                    let mut n_ren = 0usize;
                                    let mut n_del = 0usize;
                                    let mut n_other = 0usize;
                                    for c in &changes {
                                        match c {
                                            Change::Modified { .. } => n_mod += 1,
                                            Change::Created { .. } => n_created += 1,
                                            Change::Renamed { .. } => n_ren += 1,
                                            Change::Deleted { .. } => n_del += 1,
                                            _ => n_other += 1,
                                        }
                                    }
                                    app_log(&format!(
                                        "version: batch total={} mod={} created={} renamed={} deleted={} other={}",
                                        changes.len(), n_mod, n_created, n_ren, n_del, n_other
                                    ));
                                    for c in &changes {
                                        if let Change::Modified { frn, parent, name, .. } = c {
                                            // 路径解析：fsutil queryfilenamebyid 反查父目录（parent 是完整 64 位 FRN，
                                            // 未被 mask；文件 frn 在 monitor 层已 mask 48 位、fsutil 拒收 err=87，不能用）。
                                            // 映像级豁免通道，非提权可用；chcp 65001 保中文路径 UTF-8。
                                            let vol_for_fsutil = format!("{}\\", volume.trim_end_matches(['\\', ':']));
                                            let full: Option<String> = std::process::Command::new("cmd")
                                                .args(["/c", "chcp", "65001", ">nul", "&", "fsutil", "file", "queryfilenamebyid", &vol_for_fsutil, &format!("0x{parent:016X}")])
                                                .output()
                                                .ok()
                                                .filter(|o| o.status.success())
                                                .and_then(|o| {
                                                    // 输出行："A random link name to this file is \\?\D:\dir"——
                                                    // 取 \\?\ 之后的路径部分（前缀说明文字必须剥掉，否则 is_file 恒 false）
                                                    String::from_utf8_lossy(&o.stdout)
                                                        .lines()
                                                        .find(|l| l.contains(r"\\?\"))
                                                        .and_then(|l| l.split_once(r"\\?\").map(|(_, dir)| dir))
                                                        .map(|dir| format!("{dir}\\{name}"))
                                                })
                                                .filter(|cand| std::path::Path::new(cand).is_file());
                                            if full.is_none() {
                                                // 诊断：反查失败落日志（每周期的第一份即可定位环境问题）
                                                app_log(&format!("version: parent lookup miss parent=0x{parent:016X} name={name}"));
                                                continue;
                                            }
                                            let p = PathBuf::from(full.unwrap());
                                            if !p.is_file() || !managed_contains(&managed, &volume, &p) {
                                                continue;
                                            }
                                            let mut db = app_state.debounce.lock().unwrap();
                                            let now = std::time::Instant::now();
                                            let mut recent = false;
                                            if let Some(t) = db.get(frn) {
                                                recent = now.duration_since(*t).as_millis() < (VERSION_DEBOUNCE_MS as u128);
                                            }
                                            if recent {
                                                continue;
                                            }
                                            db.insert(*frn, now);
                                            if db.len() > 4096 {
                                                db.retain(|_, t| now.duration_since(*t).as_secs() < 60);
                                            }
                                            if let Some(tx) = app_state.snap_tx.lock().unwrap().as_ref() {
                                                let _ = tx.send(p);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // 序列化为前端友好的 JSON（monitor::Change 不带 Serialize，映射到本地类型）
                        let payload: Vec<serde_json::Value> = changes
                            .iter()
                            .map(|c| match c {
                                Change::Created { frn, parent, name, is_dir } => serde_json::json!({
                                    "type": "created", "frn": frn, "parent": parent, "name": name, "isDir": is_dir
                                }),
                                Change::Deleted { frn, parent, name, is_dir } => serde_json::json!({
                                    "type": "deleted", "frn": frn, "parent": parent, "name": name, "isDir": is_dir
                                }),
                                Change::Renamed { frn, parent, old, new, is_dir } => serde_json::json!({
                                    "type": "renamed", "frn": frn, "parent": parent, "old": old, "new": new, "isDir": is_dir
                                }),
                                Change::Modified { frn, parent, name, is_dir } => serde_json::json!({
                                    "type": "modified", "frn": frn, "parent": parent, "name": name, "isDir": is_dir
                                }),
                                Change::JournalWrap => serde_json::json!({ "type": "journal_wrap" }),
                            })
                            .collect();
                        let _ = app.emit("fs://changed", &payload);
                    }
                }
                Err(e) => {
                    let _ = app.emit("fs://monitor-error", format!("READ 失败 err={e}"));
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    })
}

// ---------- 建库（简化版 M1：当前从 store 现有 DB 加载；M1.1 再加全量枚举入口） ----------

fn load_from_store(state: &State<AppState>) -> Result<usize, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("DB 未就绪")?;
    let volumes = state.volumes.lock().unwrap().clone();
    let mut idx = state.idx.write().unwrap();
    let mut n = 0usize;
    // 全部已注册卷依次加载（vol_id 是复合键高位）
    for (vol_id, _root, vid) in &volumes {
        let result = st.iter_all(*vid, &mut |r: store::Row| {
            let wide: Vec<u16> = r.name.encode_utf16().collect();
            idx.add(*vol_id, r.frn, r.parent_frn, &wide, r.is_dir);
            n += 1;
        });
        result.map_err(|e| e.to_string())?;
    }
    idx.finalize();
    Ok(n)
}

fn main() {
    // 诊断：panic 全落盘（detached 线程 panic 默认无痕——上一轮建库冻结的无声真凶）
    let log_path = format!(
        "{}\\filemanager\\app.log",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    );
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
            let _ = writeln!(f, "[{}] PANIC: {}", chrono_like_now(), info);
        }
        eprintln!("PANIC: {info}");
    }));
    app_log(&format!("=== app start pid={} ===", std::process::id()));

    let volume = std::env::var("FM_VOLUME").unwrap_or_else(|_| "D:".into());
    let db_path = std::env::var("FM_DB")
        .unwrap_or_else(|_| format!("{}\\filemanager\\index.db", std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())));
    let versions_root = std::env::var("FM_VERSIONS_DIR").unwrap_or_else(|_| {
        format!("{}\\filemanager\\versions", std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
    });
    // 受管目录：落盘配置优先（managed_dirs.json，设置页写入），FM_MANAGED_DIRS 环境变量兜底。
    // 不能只靠环境变量：RunAs 提权进程用 consent 快照的旧环境块，setx 后的环境读不到。
    let cfg_path = format!(
        "{}\\filemanager\\managed_dirs.json",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    );
    let managed_dirs: Vec<String> = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| {
            // PowerShell 5.1 的 UTF8 编码会带 BOM（EF BB BF），serde_json 拒收——剥掉再解析
            let s = s.trim_start_matches('\u{FEFF}').trim();
            serde_json::from_str::<Vec<String>>(s).ok()
        })
        .unwrap_or_else(|| {
            std::env::var("FM_MANAGED_DIRS")
                .unwrap_or_default()
                .split([';', '；'])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        });
    if !managed_dirs.is_empty() {
        app_log(&format!("managed_dirs: {} 条（{}）", managed_dirs.len(), managed_dirs.join("; ")));
    }
    // FR-16 排除规则：excludes.json（设置页写入）兜底默认集
    let excludes: Vec<String> = std::fs::read_to_string(format!(
        "{}\\filemanager\\excludes.json",
        std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())
    ))
    .ok()
    .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
    .unwrap_or_else(|| {
        // 默认排除集（不污染常见垃圾：回收站/系统临时/包管理缓存）
        [
            "$RECYCLE.BIN", "System Volume Information", "*.tmp", "~$*",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    });
    app_log(&format!("excludes: {} 条", excludes.len()));

    let mut boot_idx = MemoryIndex::new();
    boot_idx.set_pinyin(pinyin_enabled());
    let state = AppState {
        idx: RwLock::new(boot_idx),
        tagdb: tags::TagDb::load(&data_dir_local()),
        store: Mutex::new(None),
        volumes: Mutex::new(Vec::new()),
        volume: Mutex::new(volume.clone()),
        db_path: Mutex::new(db_path.clone()),
        versions: Mutex::new(None),
        versions_root: Mutex::new(versions_root.clone()),
        managed_dirs: Mutex::new(managed_dirs),
        excludes: Mutex::new(excludes),
        debounce: Mutex::new(std::collections::HashMap::new()),
        snap_tx: Mutex::new(None),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(state)
        .manage(Listening(Arc::new(std::sync::atomic::AtomicBool::new(false))))
        .invoke_handler(tauri::generate_handler![
            search_files,
            list_children,
            path_of,
            resolve_path,
            resolve_path_chain,
            pinyin_get,
            pinyin_set,
            stats_top_files,
            stats_volumes,
            stats_exts,
            excludes_get,
            excludes_set,
            index_status,
            rebuild_index,
            version_list_snapshots,
            version_file_history,
            version_list_files,
            version_snapshot_now,
            version_restore,
            version_gc,
            version_diff,
            version_stats,
            version_set_managed_dirs,
            reveal_in_explorer,
            open_path,
            delete_to_trash,
            rename_path,
            dedupe_scan,
            dedupe_link_group,
            usn_diagnose,
            index_status_lite,
            tags::tags_set,
            tags::tags_get,
            tags::tags_all,
            tags::favorites_set,
            tags::favorites_get
        ])
        .setup(move |app| {
            // 单实例守卫：防止双实例并发（DB 文件锁竞争 / 建库互相覆盖）。
            // share_mode=0 = 不与任何进程共享（真独占）；第二个实例 open 会直接失败。
            // 此前误用 LOCK_*（LockFileEx 的标志）当 share_mode → 守卫形同虚设，
            // 两实例并存互握 DB 文件 → rename err=32、主库被删成中间态（2026-12-29 app.log 证据）
            {
                use std::fs::OpenOptions;
                use std::os::windows::fs::OpenOptionsExt;
                let lock_path = format!("{db_path}.lock");
                match OpenOptions::new()
                    .create(true)
                    .write(true)
                    .share_mode(0)
                    .open(&lock_path)
                {
                    Ok(f) => {
                        std::mem::forget(f); // 持锁直到进程退出（句柄由 OS 释放）
                    }
                    Err(_) => {
                        app_log("single-instance: another instance holds the lock, exiting");
                        eprintln!("另一个文件管理系统实例已在运行");
                        std::process::exit(0);
                    }
                }
            }
            // 打开/初始化 DB
            if let Some(dir) = std::path::Path::new(&db_path).parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // 冷启动拾取：上次 rename 失败遗留的 building 库。
            // 安全门槛：只接管「建库已完成」的库（done 标记由建库线程在 rename 失败兜底时写入），
            // 中途被杀的半成品（无标记）不接管——避免 rescue 到不完整数据
            let building_db = format!("{db_path}.building");
            let building_done = format!("{building_db}.done");
            // 体积护栏：building 必须显著大于主库才接管——防御「陈旧 done 标记 + 空壳 building」
            // 误吞好主库（2026-12-29 17:22 实测：done 残留 + 4KB building 让 rescue 用空库换掉了 182MB 主库）
            let sz = |p: &String| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            if std::path::Path::new(&building_done).exists()
                && sz(&building_db) > sz(&db_path) + 1024 * 1024
            {
                app_log("cold-start: rescuing completed .building db (renaming over main)");
                // 让位式：主库存在则让位到 .old；主库不存在（首次运行/被删中间态）直接上位。
                // rename 对被占用文件合法（句柄跟随），失败即回滚让位
                let old_path = format!("{db_path}.old");
                let _ = std::fs::remove_file(&old_path);
                let main_gone = !std::path::Path::new(&db_path).exists()
                    || std::fs::rename(&db_path, &old_path).is_ok();
                if main_gone && std::fs::rename(&building_db, &db_path).is_ok() {
                    let _ = std::fs::remove_file(&old_path);
                    let _ = std::fs::remove_file(&building_done);
                    for suffix in ["-wal", "-shm"] {
                        let _ = std::fs::rename(format!("{building_db}{suffix}"), format!("{db_path}{suffix}"));
                    }
                    app_log("cold-start: rescue done");
                } else if !main_gone {
                    let _ = std::fs::rename(&old_path, &db_path);
                    app_log("cold-start: rescue rename failed, using main db");
                }
            } else if std::path::Path::new(&building_done).exists() {
                app_log("cold-start: done-marker present but building not larger than main, discarding stale marker");
                let _ = std::fs::remove_file(&building_done);
            } else if std::path::Path::new(&building_db).exists() {
                app_log("cold-start: leftover .building has no done-marker, discarding (incomplete build)");
                let _ = std::fs::remove_file(&building_db);
                for suffix in ["-wal", "-shm"] {
                    let _ = std::fs::remove_file(format!("{building_db}{suffix}"));
                }
            }
            // 多卷：打开 DB → 注册卷表（D: 必在；C:/E: 探测存在即注册）→ 每卷独立 vol_id/游标
            match Store::open(&db_path) {
                Ok(st) => {
                    // 连接先入 state 槽（下方注册循环要从槽借用；此前漏装导致 0 卷注册）
                    app.state::<AppState>().store.lock().unwrap().replace(st);
                    // 卷注册：FM_VOLUME（默认 D:）必在；C:、E: 存在则注册（vol_id 按 0,1,2 分配）
                    let mut vols: Vec<String> = vec![volume.clone()];
                    for cand in ["C:", "E:"] {
                        if !vols.iter().any(|v| v.eq_ignore_ascii_case(cand)) {
                            let probe = format!("{cand}\\");
                            if std::path::Path::new(&probe).exists() {
                                vols.push(cand.to_string());
                            }
                        }
                    }
                    let mut registry = Vec::new();
                    {
                        let app_state = app.state::<AppState>();
                        let guard = app_state.store.lock().unwrap();
                        if let Some(st) = guard.as_ref() {
                            for (i, root) in vols.iter().enumerate() {
                                match st.ensure_volume(root) {
                                    Ok(vid) => registry.push((i as u8, root.clone(), vid)),
                                    Err(e) => app_log(&format!("volume: ensure {root} failed: {e}")),
                                }
                            }
                        }
                    }
                    app_log(&format!(
                        "volumes: {} 个已注册（{}）",
                        registry.len(),
                        registry.iter().map(|(v, r, _)| format!("{}={}", v, r)).collect::<Vec<_>>().join(", ")
                    ));
                    *app.state::<AppState>().volumes.lock().unwrap() = registry;
                }
                Err(e) => eprintln!("DB open failed: {e}"),
            }
            // 快照库（T6）：独立目录/独立 DB，打开失败不阻塞主流程（版本功能降级不可用）
            {
                let vr = app.state::<AppState>().versions_root.lock().unwrap().clone();
                match versioning::Versions::open(std::path::Path::new(&vr)) {
                    Ok(v) => {
                        app.state::<AppState>().versions.lock().unwrap().replace(v);
                        app_log(&format!("versions: store ready at {vr}"));
                    }
                    Err(e) => app_log(&format!("versions: open failed at {vr}: {e}（版本功能不可用）")),
                }
                // 自动快照消费线程
                let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
                *app.state::<AppState>().snap_tx.lock().unwrap() = Some(tx);
                spawn_snapshot_worker(app.handle().clone(), rx);
            }
            // 从 DB 冷启动加载内存索引（全部已注册卷）
            let n = load_from_store(&app.state::<AppState>());
            match n {
                Ok(n) => println!("内存索引冷启动：{n} 项"),
                Err(e) => eprintln!("冷启动失败：{e}"),
            }
            // 每卷一个监听线程（各自游标：volumes 表按卷独立持久化）
            let registry = {
                let app_state = app.state::<AppState>();
                let x = app_state.volumes.lock().unwrap().clone();
                x
            };
            for (vol_id, root, vid) in registry {
                let saved_cursor = {
                    let app_state = app.state::<AppState>();
                    let guard = app_state.store.lock().unwrap();
                    guard.as_ref().and_then(|s| s.cursor(vid).ok())
                };
                let apph = app.handle().clone();
                spawn_monitor(apph, vol_id, vid, root, saved_cursor);
            }
            app.state::<Listening>().0.store(true, Ordering::Relaxed);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
