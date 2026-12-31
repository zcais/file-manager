# -*- coding: utf-8 -*-
"""最终修复：py 段自描述 (py_off, py_len)，废除 py_starts 邻接链"""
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

# 1. 字段：去掉 py_starts
rep('s1',
"""    py_full: Vec<u8>,
    py_init: Vec<u8>,
    py_starts: Vec<u32>,
    py_search: bool,""",
"""    py_full: Vec<u8>,
    py_init: Vec<u8>,
    py_search: bool,""")

# 2. Entry：py_off 语义改为字节偏移 + 加 py_len
rep('s2',
"""    #[serde(skip_serializing)]
    py_off: u32, // py_starts 槽位号（与 name_off 独立——rename 后两者分道）
    is_dir: bool,
}""",
"""    #[serde(skip_serializing)]
    py_off: u32, // py_full/py_init 字节偏移（与 name_off 独立）
    #[serde(skip_serializing)]
    py_len: u32, // 拼音段字节数（0=未生成）
    is_dir: bool,
}""")

# 3. new()
rep('s3',
"""            py_full: Vec::new(),
            py_init: Vec::new(),
            py_starts: vec![0],
            py_search: false,""",
"""            py_full: Vec::new(),
            py_init: Vec::new(),
            py_search: false,""")

# 4. add() Entry 构造：py_off/py_len 初始 0
rep('s4',
"""            py_off: 0, // 拼音段写入时赋真值
            is_dir,
        });""",
"""            py_off: 0, // 拼音段写入时赋真值
            py_len: 0,
            is_dir,
        });""")

# 5. add() 拼音段：字节偏移 + 长度，无槽位
rep('s5',
"""        // 拼音段：py_starts 与 starts 各自哨兵槽化（条目持有独立 py_off）
        if self.py_search {
            let pidx = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pidx] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
            let e = self.entries.last_mut().unwrap();
            e.py_off = pidx as u32;
        }
    }
""",
"""        // 拼音段：自描述 (py_off, py_len)，无邻接依赖
        if self.py_search {
            let (full, initials) = Self::pinyin_of(&name_s);
            let e = self.entries.last_mut().unwrap();
            e.py_off = self.py_full.len() as u32;
            e.py_len = full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
        }
    }
""")

# 6. finalize 断言改 arena 等长
rep('s6',
"""        if self.py_search {
            debug_assert_eq!(self.py_starts.len(), self.entries.len() + 1);
        }
    }
""",
"""        if self.py_search {
            debug_assert_eq!(self.py_full.len(), self.py_init.len());
        }
    }
""")

# 7. rename：追加段 + 更新 py_off/py_len
rep('s7',
"""        if self.py_search {
            let pslot = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pslot] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
            let e = &mut self.entries[e_idx];
            e.py_off = pslot as u32;
        }
    }
""",
"""        if self.py_search {
            let (full, initials) = Self::pinyin_of(&name_s);
            let e = &mut self.entries[e_idx];
            e.py_off = self.py_full.len() as u32;
            e.py_len = full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
        }
    }
""")

# 8. search 哨兵
rep('s8',
"""        let py_ok = self.py_search && self.py_starts.len() == self.entries.len() + 1; // 槽位数=条目数+1（哨兵制）""",
"""        let py_ok = self.py_search && self.py_full.len() == self.py_init.len();""")

# 9. search 区间：py_off/py_len
rep('s9',
"""            // 拼音兜底：全拼或首字母命中（独立 py_off——rename 后与 name_off 分道）
            if !matched && py_ok {
                let pi = e.py_off as usize;
                let ps = self.py_starts[pi] as usize;
                let pe = self.py_starts[pi + 1] as usize;
                if ps < pe {
                    let full = std::str::from_utf8(&self.py_full[ps..pe]).unwrap_or("");
                    let init = std::str::from_utf8(&self.py_init[ps..pe]).unwrap_or("");
                    matched = full.contains(&q) || init.contains(&q);
                }
            }""",
"""            // 拼音兜底：全拼或首字母命中（自描述段 py_off/py_len，无邻接依赖）
            if !matched && py_ok && e.py_len > 0 {
                let ps = e.py_off as usize;
                let pe = ps + e.py_len as usize;
                if pe <= self.py_full.len() {
                    let full = std::str::from_utf8(&self.py_full[ps..pe]).unwrap_or("");
                    let ini = std::str::from_utf8(&self.py_init[ps..pe]).unwrap_or("");
                    matched = full.contains(&q) || ini.contains(&q);
                }
            }""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('self-describing segments applied, crlf =', crlf)
