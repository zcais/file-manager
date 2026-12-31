# -*- coding: utf-8 -*-
"""拼音开关持久化 + 管线接入（rebuild / 启动加载）"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

def rep(tag, old, new):
    global n
    c = n.count(old)
    if c == 0:
        print('skip [%s] (anchor 0)' % tag); return
    assert c == 1, 'not unique (%d) [%s]' % (c, tag)
    n = n.replace(old, new, 1)
    print('applied [%s]' % tag)

# g1: 读取函数（放 excludes_set 附近——挂在 rule_match_ex 前）
rep('g1',
"""fn excludes_get(state: State<'_, AppState>) -> Vec<String> {""",
"""/// 拼音检索开关（M2）：pinyin_search.json 持久化；改动需重建索引生效
fn pinyin_flag_path() -> String {
    format!(
        "{}\\\\filemanager\\\\pinyin_search.json",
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
fn excludes_get(state: State<'_, AppState>) -> Vec<String> {""")

# g2: rebuild 私有索引开启拼音（按持久化开关）
rep('g2',
"""        let mut new_idx = MemoryIndex::new();
        let mut rows_buf: Vec<store::Row> = Vec::with_capacity(50_000);""",
"""        let mut new_idx = MemoryIndex::new();
        let py_on = pinyin_enabled();
        new_idx.set_pinyin(py_on);
        if py_on {
            app_log("rebuild: pinyin index ON");
        }
        let mut rows_buf: Vec<store::Row> = Vec::with_capacity(50_000);""")

# g3: 启动初始 idx 开启拼音（冷启动 load_from_store 的 add 需要）
rep('g3',
"""    let state = AppState {
        idx: RwLock::new(MemoryIndex::new()),""",
"""    let mut boot_idx = MemoryIndex::new();
    boot_idx.set_pinyin(pinyin_enabled());
    let state = AppState {
        idx: RwLock::new(boot_idx),""")

# g4: 注册命令
rep('g4',
"""        invoke_handler(tauri::generate_handler![
            excludes_get,""",
"""        invoke_handler(tauri::generate_handler![
            pinyin_get,
            pinyin_set,
            excludes_get,""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('pipeline done, crlf =', crlf)
