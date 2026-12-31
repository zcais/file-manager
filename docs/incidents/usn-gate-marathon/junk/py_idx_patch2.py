# -*- coding: utf-8 -*-
"""MemoryIndex 拼音扩展 v2——归一化 \\n 匹配、CRLF 保留、锚点断言"""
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
        if tag in APPLIED:
            print('skip (already applied):', tag)
            return
        raise AssertionError('anchor 0 matches [%s]: %r' % (tag, old[:70]))
    assert c == 1, 'anchor not unique (%d) [%s]: %r' % (c, tag, old[:70])
    n = n.replace(old, new, 1)

APPLIED = {'f1', 'f2', 'f3', 'f4', 'f5'}

# 1. 字段 + new() + 开关 + pinyin_of
rep('f2', """    frn_idx: Vec<(u64, u32)>, // 排序数组 + 二分（键=frn_key）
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

rep('f3', """            names: Vec::with_capacity(1 << 26),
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

# 2. add()：name 收集 + 哨兵槽化 + 拼音生成（与 starts 锁步）
rep('f4', """    fn add(&mut self, vol: u8, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
        let off = self.names.len() as u32;
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
            self.names.extend_from_slice(s.encode_utf8(&mut buf).as_bytes());
        }
""",
"""    fn add(&mut self, vol: u8, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
        let off = self.names.len() as u32;
        let mut name_s = String::with_capacity(name.len() * 2);
        for &c in name {
            let mut buf = [0u8; 4];
            let s = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
            let enc = s.encode_utf8(&mut buf);
            self.names.extend_from_slice(enc.as_bytes());
            name_s.push_str(enc);
        }
""")

rep('f5', """        let start_idx = self.entries.len();
        if self.starts.len() == start_idx + 1 {
            self.starts[start_idx] = off; // 覆盖上一轮的哨兵
        }
        self.starts.push(self.names.len() as u32);
""",
"""        let start_idx = self.starts.len() - 1; // 哨兵槽=本次起始（rename 追加后仍成立）
        self.starts[start_idx] = off;
        self.starts.push(self.names.len() as u32);
""")

rep('f6', """        self.frn_idx.push((frn_key(vol, frn), idx));
    }

    fn finalize(&mut self) {""",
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

    fn finalize(&mut self) {""")

# 3. finalize：不变式断言
rep('f7', """        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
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

# 4. rename：统一「追加+指向」（原地分支删除——py 变长无法原地改，两 arena 锁步）
rep('f8', """        let e_idx = self.frn_idx[i].1 as usize;
        let (s, e_) = {
            let off = self.entries[e_idx].name_off as usize;
            (self.starts[off] as usize, self.starts[off + 1] as usize)
        };
        let mut buf = [0u8; 4];
        let new_bytes_len: usize = new_name
            .iter()
            .map(|&c| char::from_u32(c as u32).unwrap_or('\\u{FFFD}').encode_utf8(&mut buf).len())
            .sum();
        let old_len = e_ - s;
        if new_bytes_len <= old_len {
            // 原地覆写（新名短于旧名：尾部余量补 0 长度不变，starts 不动）
            let mut pos = s;
            for &c in new_name {
                let ch = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
                let enc = ch.encode_utf8(&mut buf).as_bytes();
                self.names[pos..pos + enc.len()].copy_from_slice(enc);
                pos += enc.len();
            }
            for b in &mut self.names[pos..e_] {
                *b = 0;
            }
        } else {
            // 新名更长：追加到 arena 尾部，改指向（旧空间留待压实）
            let off = self.names.len() as u32;
            for &c in new_name {
                let ch = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
                let enc = ch.encode_utf8(&mut buf);
                self.names.extend_from_slice(enc);
            }
            // starts 追加新长度并让 name_off 指向新段
            let start_idx = self.entries.len();
            if self.starts.len() == start_idx + 1 {
                self.starts[start_idx] = off;
            }
            self.starts.push(self.names.len() as u32);
            self.entries[e_idx].name_off = start_idx as u32;
            self.entries[e_idx].name_len = (self.names.len() as u32 - off) as u16;
        }
    }
""",
"""        let e_idx = self.frn_idx[i].1 as usize;
        // 统一「追加+指向」：names 与 py 平行 arena 各推一段（锁步），旧空间留待压实
        let mut buf = [0u8; 4];
        let slot = self.starts.len() - 1; // 哨兵槽
        let off = self.names.len() as u32;
        let mut name_s = String::with_capacity(new_name.len() * 2);
        for &c in new_name {
            let ch = char::from_u32(c as u32).unwrap_or('\\u{FFFD}');
            let enc = ch.encode_utf8(&mut buf);
            self.names.extend_from_slice(enc.as_bytes());
            name_s.push_str(enc);
        }
        self.starts[slot] = off;
        self.starts.push(self.names.len() as u32);
        self.entries[e_idx].name_off = slot as u32;
        self.entries[e_idx].name_len = (self.names.len() as u32 - off) as u16;
        if self.py_search {
            let pslot = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pslot] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
        }
    }
""")

# 5. search：py_ok 哨兵 + 三路匹配
rep("""        let quota = Arc::new(AtomicUsize::new(limit));
        let hits: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
""",
"""        let py_ok = self.py_search && self.py_starts.len() == self.entries.len() + 1;
        let quota = Arc::new(AtomicUsize::new(limit));
        let hits: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
""")

rep("""            let name = std::str::from_utf8(&self.names[s..en]).unwrap_or("");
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
print('OK 7 edits applied, crlf =', crlf)
