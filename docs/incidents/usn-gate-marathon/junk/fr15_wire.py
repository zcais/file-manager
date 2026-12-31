# -*- coding: utf-8 -*-
"""FR-15 接线：mod 声明 + search_files 用 parse + 过滤（含 limit 语义重构）"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

def rep(tag, old, new):
    global n
    c = n.count(old)
    assert c == 1, 'anchor %d [%s]' % (c, tag)
    n = n.replace(old, new, 1)
    print('applied [%s]' % tag)

# 1. mod 声明（文件头部附近——找第一个 mod 或 use 区）
rep('m1',
"""// ---------- 内存索引（T2 已验证结构""",
"""mod search_syntax;

// ---------- 内存索引（T2 已验证结构""")

# 2. search_files：解析 + 传纯文本 + 过滤
rep('m2',
"""fn search_files(state: State<'_, AppState>, query: String, limit: Option<usize>) -> Vec<Hit> {
    let volumes = state.volumes.lock().unwrap().clone();
    let (mut hits, _total) = state.idx.read().unwrap().search(&query, limit.unwrap_or(200));""",
"""fn search_files(state: State<'_, AppState>, query: String, limit: Option<usize>) -> Vec<Hit> {
    let volumes = state.volumes.lock().unwrap().clone();
    // FR-15：拆出过滤器与纯文本（纯文本走三路匹配，过滤器后置筛选）
    let parsed = search_syntax::parse(&query);
    // 过滤语义下超采样：先多取 3 倍候选，过滤后截到 limit（避免结果过少）
    let fetch = if parsed.filters.is_empty() { limit.unwrap_or(200) } else { limit.unwrap_or(200) * 3 };
    let (mut hits, _total) = state.idx.read().unwrap().search(&parsed.text, fetch);""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('wired parse')
