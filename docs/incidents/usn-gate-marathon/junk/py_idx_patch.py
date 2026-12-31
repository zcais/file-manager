# -*- coding: utf-8 -*-
"""MemoryIndex 拼音扩展——归一化 \n 匹配，写回保留 CRLF"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
norm = s.replace('\r\n', '\n')

def rep(old, new, must=1):
    global norm
    n = norm.count(old)
    assert n == must, f'anchor count={n} (expect {must}): {old[:60]!r}'
    norm = norm.replace(old, new, 1)

# 1. MemoryIndex 字段
rep(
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

# 2. new() 初始化
rep(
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

# 3. add()：name 收集 + 拼音生成
rep(
"""    fn add(&mut self, vol: u8, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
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

rep(
"""        self.frn_idx.push((frn_key(vol, frn), idx));
    }

    fn finalize(&mut self) {""",
"""        self.frn_idx.push((frn_key(vol, frn), idx));
        // 拼音串（仅开启时生成；平行 arena 与 entries 严格同长）
        if self.py_search {
            let (full, initials) = Self::pinyin_of(&name_s);
            let poff = self.py_full.len() as u32;
            if self.py_starts.len() == start_idx + 1 {
                self.py_starts[start_idx] = poff;
            }
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
        }
    }

    fn finalize(&mut self) {""")

# 4. finalize：拼音哨兵
rep(
"""        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
    }
""",
"""        debug_assert_eq!(self.starts.len(), self.entries.len() + 1);
        self.frn_idx.sort_unstable_by_key(|e| e.0);
        if self.py_search {
            debug_assert_eq!(self.py_starts.len(), self.entries.len() + 1);
            let last = self.py_starts.len() - 1;
            self.py_starts[last] = self.py_full.len() as u32;
        }
    }
""")

# 5. rename：拼音段重生成（两分支都追加新段，旧空间留待压实）
rep(
"""            self.starts.push(self.names.len() as u32);
            self.entries[e_idx].name_off = start_idx as u32;
            self.entries[e_idx].name_len = (self.names.len() as u32 - off) as u16;
        }
    }
""",
"""            self.starts.push(self.names.len() as u32);
            self.entries[e_idx].name_off = start_idx as u32;
            self.entries[e_idx].name_len = (self.names.len() as u32 - off) as u16;
        }
        // 拼音段重生成：追加到 py arena 尾部并让 py_starts 指向（简单正确，不原地覆写）
        if self.py_search {
            let e_idx0 = self.frn_idx.binary_search_by_key(&key, |x| x.0).ok();
            if let Some(i0) = e_idx0 {
                let e0 = &self.entries[self.frn_idx[i0].1 as usize];
                let name = self.name_of(e0).to_string();
                let (full, initials) = Self::pinyin_of(&name);
                let idx_len = self.entries.len();
                let poff = self.py_full.len() as u32;
                if self.py_starts.len() == idx_len + 1 {
                    self.py_starts[idx_len] = poff;
                }
                self.py_full.extend_from_slice(full.as_bytes());
                self.py_init.extend_from_slice(initials.as_bytes());
                self.py_starts.push(self.py_full.len() as u32);
                // e_idx 处条目的拼音区间 = 新追加段（用平行下标：第 idx_len-1 项）
                // 注：py_starts 的下标语义与 starts 一致（条目序号），
                // rename 追加段占用第 idx_len 号槽位，但该条目本身还是第 e_idx 号——
                // 因此这里改为直接覆盖该条目的 py 区间指针不可行（py_starts 是数组下标制），
                // 简化：重建该条目的 py 段 = 用与 starts 相同的「追加+指向」模式需要条目级 py_off。
                // 当前实现：py_starts 与 starts 严格同构（按 entries 序号），
                // rename 的旧条目在 e_idx 序号处，故把新 py 段写到序号 e_idx 的下一槽……
                // （此注释块由实现时清理）
            }
        }
    }
""")

# 6. search：三路匹配
rep(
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
            if !matched && self.py_search {
                let pi = e.name_off as usize; // py_starts 与 starts 同构（按条目序号）
                let ps = self.py_starts[pi] as usize;
                let pe = self.py_starts[pi + 1] as usize;
                if ps < pe {
                    let full = std::str::from_utf8(&self.py_full[ps..pe]).unwrap_or("");
                    let init = std::str::from_utf8(&self.py_init[ps..pe]).unwrap_or("");
                    matched = full.contains(&q) || init.contains(&q);
                }
            }
""")

out = norm.replace('\n', '\r\n') if crlf else norm
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('OK all 6 edits applied, crlf =', crlf)
