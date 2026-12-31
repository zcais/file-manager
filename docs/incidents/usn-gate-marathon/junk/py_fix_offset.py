# -*- coding: utf-8 -*-
"""修复 rename 后 name_off/py 槽位错位：Entry 加独立 py_off"""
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

# 1. Entry 加 py_off（仅拼音开启时有意义；py_starts 槽位号）
rep('e1',
"""    #[serde(skip_serializing)]
    name_off: u32,
    name_len: u16,
    is_dir: bool,
}""",
"""    #[serde(skip_serializing)]
    name_off: u32,
    name_len: u16,
    #[serde(skip_serializing)]
    py_off: u32, // py_starts 槽位号（与 name_off 独立——rename 后两者分道）
    is_dir: bool,
}""")

# 2. add()：py_off = py_starts 尾槽
rep('e2',
"""        // 拼音段：与 starts 严格锁步（每次 add 各推一段，序号永远平行）
        if self.py_search {
            let pidx = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pidx] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
        }
    }
""",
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
""")

# 3. add() Entry 构造补 py_off 初始值（拼音段写入前先占位，add 尾段再赋真值）
rep('e3',
"""        let idx = self.entries.len() as u32;
        self.entries.push(Entry {
            frn,
            parent,
            vol,
            name_off: start_idx as u32, // name_off = starts 数组下标（不是字节偏移！）
            name_len: (self.names.len() as u32 - off) as u16,
            is_dir,
        });""",
"""        let idx = self.entries.len() as u32;
        self.entries.push(Entry {
            frn,
            parent,
            vol,
            name_off: start_idx as u32, // name_off = starts 数组下标（不是字节偏移！）
            name_len: (self.names.len() as u32 - off) as u16,
            py_off: 0, // 拼音段写入时赋真值
            is_dir,
        });""")

# 4. rename()：py 段追加后更新 e_idx 条目的 py_off
rep('e4',
"""        if self.py_search {
            let pslot = self.py_starts.len() - 1;
            let (full, initials) = Self::pinyin_of(&name_s);
            self.py_starts[pslot] = self.py_full.len() as u32;
            self.py_full.extend_from_slice(full.as_bytes());
            self.py_init.extend_from_slice(initials.as_bytes());
            self.py_starts.push(self.py_full.len() as u32);
        }
    }
""",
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
""")

# 5. search：用 e.py_off 而非 name_off
rep('e5',
"""            // 拼音兜底：全拼或首字母命中（py_starts 序号 == name_off，锁步不变式）
            if !matched && py_ok {
                let pi = e.name_off as usize;
                let ps = self.py_starts[pi] as usize;
                let pe = self.py_starts[pi + 1] as usize;""",
"""            // 拼音兜底：全拼或首字母命中（独立 py_off——rename 后与 name_off 分道）
            if !matched && py_ok {
                let pi = e.py_off as usize;
                let ps = self.py_starts[pi] as usize;
                let pe = self.py_starts[pi + 1] as usize;""")

# 6. py_ok 哨兵增强：py_off 语义校验（条目数 +1 槽位）
rep('e6',
"""        let py_ok = self.py_search && self.py_starts.len() == self.entries.len() + 1;""",
"""        let py_ok = self.py_search && self.py_starts.len() == self.entries.len() + 1; // 槽位数=条目数+1（哨兵制）""")

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('fix applied, crlf =', crlf)
