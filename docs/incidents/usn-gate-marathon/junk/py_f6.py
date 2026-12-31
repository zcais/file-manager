# -*- coding: utf-8 -*-
"""f6 单独补丁：rename 统一「追加+指向」"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

old = """        let e_idx = self.frn_idx[i].1 as usize;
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
            // 原地覆写（新名短于旧名：尾部余量填 0 长度不变，starts 不动）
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
                let enc = ch.encode_utf8(&mut buf).as_bytes();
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
"""

new = """        let e_idx = self.frn_idx[i].1 as usize;
        // 统一「追加+指向」：names 与 py 平行 arena 各推一段（锁步），旧空间留待压实
        let mut buf = [0u8; 4];
        let slot = self.starts.len() - 1; // 哨兵槽=本次起始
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
"""

assert n.count(old) == 1, 'f6 anchor count=%d' % n.count(old)
n = n.replace(old, new, 1)
out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('f6 applied, crlf =', crlf)
