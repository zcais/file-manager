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
        self.starts.push(self.names.len() as u32);
        let idx = self.entries.len() as u32;
        self.entries.push(Entry {
            frn,
            parent,
            name_off: off,
            name_len: (self.names.len() as u32 - off) as u16,
            is_dir,
        });
        self.frn_idx.push((frn, idx));
    }

    fn finalize(&mut self) {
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

    /// FRN → 完整路径（父链回溯 + 迭代）
    fn path_of(&self, frn: u64) -> Option<String> {
        let mut parts = Vec::new();
        let mut cur = frn;
        for _ in 0..64 {
            let e = self.find_by_frn(cur)?;
            if e.parent == cur {
                break;
            } // 根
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
                        frn: e.frn,
                        parent: e.parent,
                        name: name.to_string(),
                        is_dir: e.is_dir,
                        path: None,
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
    frn: u64,
    parent: u64,
    name: String,
    is_dir: bool,
    path: Option<String>,
}

// ---------- commands ----------

#[tauri::command]
fn search_files(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Vec<Hit> {
    let (mut hits, _total) = state.idx.read().unwrap().search(&query, limit.unwrap_or(200));
    // 内存索引无 size/mtime（T2 决策：下沉 SQLite）；path 延迟按需补前 50 条
    let idx = state.idx.read().unwrap();
    for h in hits.iter_mut().take(50) {
        h.path = idx.path_of(h.frn);
    }
    hits
}

#[derive(Serialize)]
struct ChildRow {
    frn: u64,
    parent: u64,
    name: String,
    is_dir: bool,
    size: u64,
    mtime: u64,
}

#[tauri::command]
fn list_children(state: State<'_, AppState>, parent_frn: u64) -> Result<Vec<ChildRow>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    st.list_children(parent_frn)
        .map(|rows| {
            rows.into_iter()
                .map(|r| ChildRow {
                    frn: r.frn,
                    parent: r.parent_frn,
                    name: r.name,
                    is_dir: r.is_dir,
                    size: r.size,
                    mtime: r.mtime,
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn path_of(state: State<'_, AppState>, frn: u64) -> Result<String, String> {
    state
        .idx
        .read()
        .unwrap()
        .path_of(frn)
        .ok_or_else(|| format!("FRN {frn} 不在内存索引中"))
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
        let _ = apph.emit("fs://rebuild-busy", true);
        let t0 = Instant::now();
        // 临时 DB（建完原子替换语义：直接用新文件名，完成后 swap）
        let tmp_db = format!("{db_path}.building");
        let _ = std::fs::remove_file(&tmp_db);
        let store = match Store::open(&tmp_db, &volume) {
            Ok(s) => s,
            Err(e) => {
                REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                let _ = apph.emit("fs://rebuild-error", format!("临时 DB 打开失败：{e}"));
                return;
            }
        };
        let mut new_idx = MemoryIndex::new();
        let mut rows_buf: Vec<store::Row> = Vec::with_capacity(50_000);
        let mut route = String::new();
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
                    size: 0, // 遍历路线 size 可得，MFT 路线恒 0——统一 M1 先 0（M2 增量补）
                    mtime: 0,
                });
                if rows_buf.len() >= 50_000 {
                    let _ = store.bulk_insert(&rows_buf, 10_000);
                    rows_buf.clear();
                }
            },
            &mut |n, msg| {
                let _ = apph.emit("fs://rebuild-progress", serde_json::json!({ "count": n, "message": msg }));
            },
        );
        match r {
            Ok((rt, n)) => {
                route = rt;
                if !rows_buf.is_empty() {
                    let _ = store.bulk_insert(&rows_buf, 10_000);
                }
                new_idx.finalize();
                // 原子替换：swap 内存索引 + DB 文件
                {
                    let app_state = apph.state::<AppState>();
                    *app_state.idx.write().unwrap() = new_idx;
                    *app_state.store.lock().unwrap() = Some(store);
                }
                let _ = std::fs::remove_file(&db_path);
                for suffix in ["", "-wal", "-shm"] {
                    let _ = std::fs::rename(format!("{tmp_db}{suffix}"), format!("{db_path}{suffix}"));
                }
                let secs = t0.elapsed().as_secs_f64();
                let _ = apph.emit(
                    "fs://rebuild-done",
                    serde_json::json!({ "count": n, "seconds": secs, "route": route }),
                );
            }
            Err(e) => {
                let _ = apph.emit("fs://rebuild-error", format!("建库失败：{e}"));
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
                        // 同步内存索引（重命名=新名 upsert / 删除=移除）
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
                        // 持久化游标 + 变更行
                        if let Some(st) = app.state::<AppState>().store.lock().unwrap().as_ref() {
                            let _ = st.set_cursor(js.journal_id, js.next_usn);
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
            index_status,
            rebuild_index
        ])
        .setup(move |app| {
            // 打开/初始化 DB
            if let Some(dir) = std::path::Path::new(&db_path).parent() {
                let _ = std::fs::create_dir_all(dir);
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
