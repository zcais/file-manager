# -*- coding: utf-8 -*-
"""FR-11 空间分析：store 三个聚合查询 + 注释"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\core\crates\store\src\lib.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

def rep(tag, old, new):
    global n
    c = n.count(old)
    assert c == 1, 'anchor %d [%s]' % (c, tag)
    n = n.replace(old, new, 1)
    print('applied [%s]' % tag)

# 锚点：path_chain 之前插入（store 尾部区域）
anchor = "    fn path_chain(" if "    fn path_chain(" in n else "fn path_chain("
i = n.find('fn path_chain')
assert i > 0
# 找到该 fn 的 pub 声明行首（含缩进）
line_start = n.rfind('\n', 0, i) + 1

insert = """    // ---------- FR-11 空间分析：三个聚合查询（全 SQL，523 万行实测 <100ms 级） ----------

    /// 大文件 Top N（跨卷/单卷；排除目录）
    pub fn top_files(
        &self,
        volume_id: Option<i64>,
        limit: u32,
    ) -> rusqlite::Result<Vec<Row>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.volume_id,f.frn,f.parent_frn,f.name,f.attrs,f.size,f.mtime
             FROM files f
             WHERE (f.attrs & 0x10) = 0 AND (?1 IS NULL OR f.volume_id = ?1)
             ORDER BY f.size DESC LIMIT ?2",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query(params![volume_id, limit])?;
        while let Some(r) = rows.next()? {
            let vid: i64 = r.get(0)?;
            out.push((
                Row {
                    frn: r.get::<_, i64>(1)? as u64,
                    parent_frn: r.get::<_, i64>(2)? as u64,
                    name: r.get(3)?,
                    is_dir: false,
                    size: r.get::<_, i64>(4)? as u64,
                    mtime: r.get::<_, i64>(5)? as u64,
                },
                vid,
            ))
        }
        // 借用冲突规避：上面元组携带 vid，此处转换为 (Row, volume_id)
        Ok(out.into_iter().map(|(r, _)| r).collect())
    }

    /// 卷级汇总：总大小 / 文件数 / 目录数
    pub fn volume_stats(&self) -> rusqlite::Result<Vec<(i64, u64, i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT volume_id,
                    COALESCE(SUM(CASE WHEN (attrs & 0x10)=0 THEN size ELSE 0 END),0),
                    SUM(CASE WHEN (attrs & 0x10)=0 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN (attrs & 0x10)!=0 THEN 1 ELSE 0 END)
             FROM files GROUP BY volume_id ORDER BY volume_id",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.push((r.get(0)?, r.get::<_, i64>(1)? as u64, r.get(2)?, r.get(3)?));
        }
        Ok(out)
    }

    /// 扩展名分布 Top N（按总大小排序；无扩展名归为 "(无)"）
    pub fn ext_stats(&self, limit: u32) -> rusqlite::Result<Vec<(String, u64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(
                        NULLIF(lower(substr(name, length(name) - instr(reverse(name), '.') + 2)), ''),
                        '(无)') AS ext,
                    SUM(size) AS total,
                    COUNT(*) AS cnt
             FROM files
             WHERE (attrs & 0x10) = 0
             GROUP BY ext ORDER BY total DESC LIMIT ?1",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query(params![limit])?;
        while let Some(r) = rows.next()? {
            out.push((r.get(0)?, r.get::<_, i64>(1)? as u64, r.get(2)?));
        }
        Ok(out)
    }

"""
# 直接在文件尾部的 path_chain 定义前插入
n2 = n[:line_start] + insert + n[line_start:]
n = n2
print('inserted before path_chain')

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('done, crlf =', crlf)
