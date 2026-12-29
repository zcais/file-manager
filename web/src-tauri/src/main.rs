// T5 app-tauri：L3 编排层
// commands: search_files(内存索引即输即搜) / list_children(目录浏览) / path_of(FRN→路径) / index_status
// events:   fs://changed —— monitor 线程语义归并变更实时推送
// 门禁适配（2026-12 实测定论）：QUERY 被拦走 fsutil-fallback（monitor 内置），READ 用 GENERIC_READ 句柄

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use monitor::Change;
use rayon::prelude::*;
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State};

// ---------- 内存索引（T2 已验证结构：arena 名字区 + 24B 记录 + frn 排序数组） ----------

#[derive(Clone, Serialize)]
struct Entry {
    frn: u64,
    parent: u64,
    #[serde(skip_serializing)]
    name_off: u32,
    name_len: u16,
    is_dir: bool,
}

struct MemoryIndex {
    names: Vec<u8>,
    starts: Vec<u32>, // starts[i] = 第 i 个名字起始偏移（+末尾哨兵）
    entries: Vec<Entry>,
    frn_idx: Vec<(u64, u32)>, // 排序数组 + 二分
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
        }
    }

    fn add(&mut self, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
        let off = self.names.len() as u32;
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\u{FFFD}');
            self.names.extend_from_slice(s.encode_utf8(&mut buf).as_bytes());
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
            name_off: start_idx as u32, // name_off = starts 数组下标（不是字节偏移！）
            name_len: (self.names.len() as u32 - off) as u16,
            is_dir,
        });
        self.frn_idx.push((frn, idx));
    }

    fn finalize(&mut self) {
        // 不变式由 add() 维护：starts.len() == entries.len() + 1（末项即名字区总长哨兵）
        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
    }

    fn name_of(&self, e: &Entry) -> &str {
        let s = self.starts[e.name_off as usize] as usize;
        let e_ = self.starts[e.name_off as usize + 1] as usize;
        std::str::from_utf8(&self.names[s..e_]).unwrap_or("")
    }

    fn find_by_frn(&self, frn: u64) -> Option<&Entry> {
        self.frn_idx
            .binary_search_by_key(&frn, |e| e.0)
            .ok()
            .map(|i| &self.entries[self.frn_idx[i].1 as usize])
    }

    /// FRN → 完整路径（父链回溯 + 迭代）。
    /// 终止条件：parent==自身（MFT 根）或 parent==0/5（卷根，遍历路线根不入索引）
    fn path_of(&self, frn: u64) -> Option<String> {
        let mut parts = Vec::new();
        let mut cur = frn;
        for _ in 0..64 {
            let e = self.find_by_frn(cur)?;
            if e.parent == cur || e.parent == 0 || e.parent == 5 {
                break;
            }
            parts.push(self.name_of(e).to_string());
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
            let matched = if name.is_char_boundary(0) {
                name.to_lowercase().contains(&q)
            } else {
                false
            };
            if matched {
                total.fetch_add(1, Ordering::Relaxed);
                if quota.fetch_sub(1, Ordering::Relaxed) > 0 {
                    hits.lock().unwrap().push(Hit {
                        frn: e.frn.to_string(),
                        parent: e.parent.to_string(),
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
    volume: Mutex<String>,
    db_path: Mutex<String>,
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

#[tauri::command]
fn search_files(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Vec<Hit> {
    let volume = state.volume.lock().unwrap().clone();
    let (mut hits, _total) = state.idx.read().unwrap().search(&query, limit.unwrap_or(200));
    {
        let idx = state.idx.read().unwrap();
        let guard = state.store.lock().unwrap();
        let st = guard.as_ref();
        let prefix: String = format!("{}:\\", volume.trim_end_matches(['\\', ':']));
        for h in hits.iter_mut() {
            // frn 已字符串化（>2^53 精度），Rust 侧 parse 回 u64 补 path/size/mtime
            let frn = h.frn.parse::<u64>().unwrap_or(0);
            h.path = idx
                .path_of(frn)
                .map(|p| prefix.clone() + &p);
            // size/mtime 从 SQLite 补（200 行 × 主键查询，毫秒级）
            if let Some(st) = st {
                if let Ok(Some(row)) = st.get(frn) {
                    h.size = row.size;
                    h.mtime = row.mtime;
                }
            }
        }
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

#[tauri::command]
fn list_children(state: State<'_, AppState>, parent_frn: String) -> Result<Vec<ChildRow>, String> {
    let pf = parent_frn.parse::<u64>().map_err(|_| format!("非法 FRN：{parent_frn}"))?;
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    st.list_children_counts(pf)
        .map(|rows| {
            rows.into_iter()
                .map(|(r, cnt)| ChildRow {
                    frn: r.frn.to_string(),
                    parent: r.parent_frn.to_string(),
                    name: r.name,
                    is_dir: r.is_dir,
                    size: r.size,
                    mtime: r.mtime,
                    items: if r.is_dir { cnt } else { None },
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn path_of(state: State<'_, AppState>, frn: String) -> Result<String, String> {
    let f = frn.parse::<u64>().map_err(|_| format!("非法 FRN：{frn}"))?;
    state
        .idx
        .read()
        .unwrap()
        .path_of(f)
        .ok_or_else(|| format!("FRN {frn} 不在内存索引中"))
}

#[tauri::command]
fn resolve_path(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let volume = state.volume.lock().unwrap().clone();
    let store = state.store.lock().unwrap();
    let st = store.as_ref().ok_or("索引库未就绪（请先建库）")?;
    st.frn_by_path(&volume, &path)
        .map_err(|e| format!("路径查询失败：{e}"))?
        .map(|f| f.to_string())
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
    let volume = state.volume.lock().unwrap().clone();
    let store = state.store.lock().unwrap();
    let st = store.as_ref().ok_or("索引库未就绪（请先建库）")?;
    let chain = st
        .path_chain(&volume, &path)
        .map_err(|e| format!("路径查询失败：{e}"))?;
    if chain.is_empty() {
        return Err(format!("路径不在索引中：{path}"));
    }
    Ok(chain
        .into_iter()
        .map(|s| PathChainSeg { frn: s.frn.to_string(), name: s.name })
        .collect())
}

#[derive(Serialize)]
struct IndexStatus {
    indexed: usize,
    db_rows: i64,
    volume: String,
    listening: bool,
}

#[tauri::command]
fn index_status(state: State<'_, AppState>, listening: State<'_, Listening>) -> IndexStatus {
    let db_rows = state
        .store
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|s| s.count().ok())
        .unwrap_or(-1);
    IndexStatus {
        indexed: state.idx.read().unwrap().entries.len(),
        db_rows,
        volume: state.volume.lock().unwrap().clone(),
        listening: listening.0.load(Ordering::Relaxed),
    }
}

struct Listening(pub Arc<std::sync::atomic::AtomicBool>);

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
    let volume = state.volume.lock().unwrap().clone();
    let db_path = state.db_path.lock().unwrap().clone();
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
        let store = match Store::open(&tmp_db, &volume) {
            Ok(s) => s,
            Err(e) => {
                REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                app_log(&format!("rebuild: tmp db open failed err={e}"));
                emit_ok("fs://rebuild-error", serde_json::json!(format!("临时 DB 打开失败：{e}")));
                return;
            }
        };
        app_log("rebuild: tmp db opened");
        // 线程内私有索引（不在建库过程中触碰主状态锁——16:10 BEX64 崩溃根因：
        // 建库线程与监听线程/前端 invoke 竞争 RwLock/Mutex，panicked 后 fail-fast）
        let mut new_idx = MemoryIndex::new();
        let mut rows_buf: Vec<store::Row> = Vec::with_capacity(50_000);
        let volume_root = volume.clone();
        let r = monitor::build_inventory(
            &volume_root,
            |row| {
                let wide: Vec<u16> = row.name.encode_utf16().collect();
                new_idx.add(row.frn, row.parent_frn, &wide, row.is_dir);
                rows_buf.push(store::Row {
                    frn: row.frn,
                    parent_frn: row.parent_frn,
                    name: row.name,
                    is_dir: row.is_dir,
                    size: row.size,
                    mtime: row.mtime,
                });
                if rows_buf.len() >= 50_000 {
                    let _ = store.bulk_insert(&rows_buf, 10_000);
                    rows_buf.clear();
                }
            },
            &mut |n, msg| {
                emit_ok("fs://rebuild-progress", serde_json::json!({ "count": n, "message": msg }));
            },
        );
        match r {
            Ok((_rt, n)) => {
                app_log(&format!("rebuild: inventory done n={n} route={_rt}"));
                if !rows_buf.is_empty() {
                    let _ = store.bulk_insert(&rows_buf, 10_000);
                }
                app_log("rebuild: final bulk_insert done, finalizing index");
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
                // 重开数据库装回 state（无论 rename 成败，路径上都存在）
                match Store::open(&new_store_path, &volume) {
                    Ok(st) => {
                        apph.state::<AppState>().store.lock().unwrap().replace(st);
                    }
                    Err(e) => app_log(&format!("rebuild: reopen db failed err={e}")),
                }
                app_log(&format!("rebuild: db replaced={replaced}, total {:.1}s", t0.elapsed().as_secs_f64()));
                let secs = t0.elapsed().as_secs_f64();
                emit_ok(
                    "fs://rebuild-done",
                    serde_json::json!({ "count": n, "seconds": secs, "route": "walk" }),
                );
                app_log("rebuild: done event emitted");
            }
            Err(e) => {
                emit_ok("fs://rebuild-error", serde_json::json!(format!("建库失败：{e}")));
            }
        }
        REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
    Ok("建库已启动".into())
}

static REBUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------- 监听线程：fsutil-fallback 拿游标 → READ 循环 → 变更推事件 + 更新索引 ----------

fn spawn_monitor(app: AppHandle, volume: String) -> std::thread::JoinHandle<()> {
    let root = volume.trim_end_matches(['\\', ':']).to_string();
    std::thread::spawn(move || {
        let h = match monitor::open_volume(&root) {
            Ok(h) => h,
            Err(e) => {
                let _ = app.emit("fs://monitor-error", format!("打开卷 {root} 失败 err={e}（需要管理员）"));
                return;
            }
        };
        let js = match monitor::query_journal(h, &root) {
            Ok(js) => js,
            Err(e) => {
                let _ = app.emit("fs://monitor-error", format!("QUERY 失败 err={e}"));
                return;
            }
        };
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
                                            rebuilt.add(*frn, *parent, &wide, *is_dir);
                                        }
                                        Change::Deleted { frn, .. } => {
                                            if let Some(pos) = rebuilt.frn_idx.iter().position(|(f, _)| f == frn) {
                                                let (_, idx0) = rebuilt.frn_idx[pos];
                                                rebuilt.entries[idx0 as usize].frn = u64::MAX; // 墓碑
                                                rebuilt.frn_idx.remove(pos);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                rebuilt.finalize();
                                *mi = rebuilt;
                            }
                            // 同步 SQLite（浏览页数据源）+ 持久化游标：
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
                                                let _ = st.upsert(&store::Row {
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
                                                if let Ok(Some(mut row)) = st.get(*frn) {
                                                    row.mtime = std::time::SystemTime::now()
                                                        .duration_since(std::time::UNIX_EPOCH)
                                                        .map(|d| d.as_secs())
                                                        .unwrap_or(0);
                                                    let _ = st.upsert(&row);
                                                }
                                            }
                                            Change::Deleted { frn, .. } => {
                                                let _ = st.delete(*frn);
                                            }
                                            Change::JournalWrap => {}
                                        }
                                    }
                                }
                            }
                            // 持久化游标（建库期间不写主 DB 游标，避免锁竞争）
                            if let Some(st) = app.state::<AppState>().store.lock().unwrap().as_ref() {
                                let _ = st.set_cursor(js.journal_id, js.next_usn);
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
    let mut idx = state.idx.write().unwrap();
    let mut n = 0usize;
    let result = st.iter_all(&mut |r: store::Row| {
        let wide: Vec<u16> = r.name.encode_utf16().collect();
        idx.add(r.frn, r.parent_frn, &wide, r.is_dir);
        n += 1;
    });
    result.map_err(|e| e.to_string())?;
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

    let state = AppState {
        idx: RwLock::new(MemoryIndex::new()),
        store: Mutex::new(None),
        volume: Mutex::new(volume.clone()),
        db_path: Mutex::new(db_path.clone()),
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
            index_status,
            rebuild_index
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
            match Store::open(&db_path, &volume) {
                Ok(st) => {
                    app.state::<AppState>().store.lock().unwrap().replace(st);
                }
                Err(e) => eprintln!("DB open failed: {e}"),
            }
            // 从 DB 冷启动加载内存索引
            let n = load_from_store(&app.state::<AppState>());
            match n {
                Ok(n) => println!("内存索引冷启动：{n} 项"),
                Err(e) => eprintln!("冷启动失败：{e}"),
            }
            // 启动监听线程
            let apph = app.handle().clone();
            spawn_monitor(apph, volume.clone());
            app.state::<Listening>().0.store(true, Ordering::Relaxed);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
