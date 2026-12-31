# -*- coding: utf-8 -*-
"""剩余补丁 f1/f2/f3/f4/f5/f7/f8（f6 已落）"""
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
        print('skip [%s] (anchor 0)' % tag)
        return
    assert c == 1, 'anchor not unique (%d) [%s]' % (c, tag)
    n = n.replace(old, new, 1)
    print('applied [%s]' % tag)

# f1: 字段
rep('f1',
"""    frn_idx: Vec<(u64, u32)>, // 排序数组 + 二分（键=frn_key）
}

impl Default for MemoryIndex {""",
"""    frn_idx: Vec<(u64, u32)>, // 排序数组 + 二分（键=frn_key）
    // FR-02·拼音检索（M2）：平行 arena；开关关闭时为空
    py_full: Vec<u8>,
    py_init: Vec<u8>,
    py_starts: Vec<u32>,
    py_search: bool,
}

impl Default for MemoryIndex {""")

# f2: new() + set_pinyin + pinyin_of
rep('f2',
"""            names: Vec::with_capacity(1 << 26),
            starts: vec![0],
            entries: Vec::new(),
            frn_idx: Vec::new(),
        }
    }
""",
"""            names: Vec::with_capacity(1 << 26),
            starts: vec![0],
            entries: Vec::new(),
            frn_idx: Vec::new(),
            py_full: Vec::new(),
            py_init: Vec::new(),
            py_starts: vec![0],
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
""")

# f3: add() name 收集
rep('f3',
"""        let off = self.names.len() as u32;
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
            self.names.extend_from_slice(s.encode_utf8(&mut buf).as_bytes());
        }
""",
"""        let off = self.names.len() as u32;
        let mut name_s = String::with_capacity(name.len() * 2);
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
            let enc = s.encode_utf8(&mut buf);
            self.names.extend_from_slice(enc.as_bytes());
            name_s.push_str(enc);
        }
""")

# f4: add() 拼音生成（锁步哨兵槽）
rep('f4',
"""        self.frn_idx.push((frn_key(vol, frn), idx));
    }
""",
"""        self.frn_idx.push((frn_key(vol, frn), idx));
        // 拼音段：与 starts 严格锁步（每次 add 各推一段，序号永远平行）
        if self.py_search {
            let pidx = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pidx] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
        }
    }
""")

# f5: finalize 断言
rep('f5',
"""        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
    }
""",
"""        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
        if self.py_search {
            debug_assert_eq!(self.py_starts.len(), self.entries.len() + 1);
        }
    }
""")

# f7: search 哨兵
rep('f7',
"""        let quota = Arc::new(AtomicUsize::new(limit));
        let hits: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
""",
"""        let py_ok = self.py_search && self.py_starts.len() == self.entries.len() + 1;
        let quota = Arc::new(AtomicUsize::new(limit));
        let hits: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
""")

# f8: search 三路匹配
rep('f8',
"""            let name = std::str::from_utf8(&self.names[s..en]).unwrap_or("");
            let matched = if name.is_char_boundary(0) {
                name.to_lowercase().contains(&q)
            } else {
                false
            };
""",
"""            let name = std::str::from_utf8(&self.names[s..en]).unwrap_or("");
            let mut matched = if name.is_char_boundary(0) {
                name.to_lowercase().contains(&q)
            } else {
                false
            };
            // 拼音兜底：全拼或首字母命中（py_starts 序号 == name_off，锁步不变式）
            if !matched && py_ok {
                let pi = e.name_off as usize;
                let ps = self.py_starts[pi] as usize;
                let pe = self.py_starts[pi + 1] as usize;
                if ps < pe {
                    let full = std::str::from_utf8(&self.py_full[ps..pe]).unwrap_or("");
                    let init = std::str::from_utf8(&self.py_init[ps..pe]).unwrap_or("");
                    matched = full.contains(&q) || init.contains(&q);
                }
            }
""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('ALL DONE, crlf =', crlf)
