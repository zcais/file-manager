# -*- coding: utf-8 -*-
"""FR-15 过滤落地 v2：在 return hits 前应用过滤器"""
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

# 在 "    }\n    hits\n}"（path 补齐循环后）插入过滤
rep('m3',
"""    }
    hits
}

#[derive(Serialize)]
struct ChildRow {""",
"""    }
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
struct ChildRow {""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('filter applied')
