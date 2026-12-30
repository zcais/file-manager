// T3 infra-store：SQLite 持久化层——WAL、批量写入、流式冷启动、USN 游标断点续传
// 多卷架构（2026-12-30）：单文件单连接承载 N 个卷；所有方法带 volume_id 参数
// （不再构造期绑定单卷）；游标随 volumes 表天然按卷独立
use rusqlite::{params, Connection};

/// 路径链上的一段（逐级解析产物：FRN + 该级名称）
pub struct PathSeg {
    pub frn: u64,
    pub name: String,
}

/// 一行文件记录（size/mtime 按架构决策只存这里，内存索引不背）
pub struct Row {
    pub frn: u64,
    pub parent_frn: u64,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: u64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// 打开（或创建）索引库；WAL + 调优 pragma 一次到位。
    /// 多卷：不再绑定单一 volume_id，各方法显式传卷
    pub fn open(db_path: &str) -> rusqlite::Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "cache_size", -65536)?; // 64MB 页缓存
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        Self::migrate(&conn)?;
        Ok(Self { conn })
    }

    /// 兼容旧签名：打开并确保某卷存在（返回 volume_id）
    pub fn open_with_volume(db_path: &str, volume_root: &str) -> rusqlite::Result<(Self, i64)> {
        let s = Self::open(db_path)?;
        let vid = s.ensure_volume(volume_root)?;
        Ok((s, vid))
    }

    /// 迁移：PRAGMA user_version 单调推进，后续加表/加列都在这里追加版本分支
    fn migrate(conn: &Connection) -> rusqlite::Result<()> {
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v < 1 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS volumes(
                   id INTEGER PRIMARY KEY,
                   root TEXT NOT NULL UNIQUE,
                   journal_id INTEGER NOT NULL DEFAULT 0,
                   next_usn INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE TABLE IF NOT EXISTS files(
                   volume_id INTEGER NOT NULL,
                   frn INTEGER NOT NULL,
                   parent_frn INTEGER NOT NULL,
                   name TEXT NOT NULL,
                   attrs INTEGER NOT NULL,
                   size INTEGER NOT NULL DEFAULT 0,
                   mtime INTEGER NOT NULL DEFAULT 0,
                   PRIMARY KEY(volume_id, frn)
                 ) WITHOUT ROWID;
                 CREATE INDEX IF NOT EXISTS idx_files_parent ON files(volume_id, parent_frn);
                 COMMIT;",
            )?;
            conn.pragma_update(None, "user_version", 1)?;
        }
        Ok(())
    }

    /// 确保卷存在，返回其 volume_id（幂等）
    pub fn ensure_volume(&self, root: &str) -> rusqlite::Result<i64> {
        match self.conn.query_row("SELECT id FROM volumes WHERE root=?1", params![root], |r| r.get(0)) {
            Ok(id) => Ok(id),
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                self.conn.execute("INSERT INTO volumes(root) VALUES(?1)", params![root])?;
                Ok(self.conn.last_insert_rowid())
            }
            Err(e) => Err(e),
        }
    }

    /// 批量写入指定卷：每 batch_size 行一个事务（千万级吞吐关键；单行事务会慢百倍）
    pub fn bulk_insert(&self, volume_id: i64, rows: &[Row], batch_size: usize) -> rusqlite::Result<()> {
        let mut i = 0;
        while i < rows.len() {
            let end = (i + batch_size).min(rows.len());
            let tx = self.conn.unchecked_transaction()?;
            {
                let mut stmt = tx.prepare(
                    "INSERT OR REPLACE INTO files(volume_id,frn,parent_frn,name,attrs,size,mtime)
                     VALUES(?1,?2,?3,?4,?5,?6,?7)",
                )?;
                for r in &rows[i..end] {
                    stmt.execute(params![
                        volume_id,
                        r.frn as i64,
                        r.parent_frn as i64,
                        r.name,
                        if r.is_dir { 0x10 } else { 0x20 },
                        r.size as i64,
                        r.mtime as i64
                    ])?;
                }
            }
            tx.commit()?;
            i = end;
        }
        Ok(())
    }

    /// 流式遍历指定卷（冷启动重建内存索引；回调式避免 10M 行中间 Vec）
    pub fn iter_all(&self, volume_id: i64, mut f: impl FnMut(Row)) -> rusqlite::Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT frn,parent_frn,name,attrs,size,mtime FROM files WHERE volume_id=?1",
        )?;
        let mut rows = stmt.query(params![volume_id])?;
        while let Some(r) = rows.next()? {
            let attrs: i64 = r.get(3)?;
            f(Row {
                frn: r.get::<_, i64>(0)? as u64,
                parent_frn: r.get::<_, i64>(1)? as u64,
                name: r.get(2)?,
                is_dir: attrs & 0x10 != 0,
                size: r.get::<_, i64>(4)? as u64,
                mtime: r.get::<_, i64>(5)? as u64,
            });
        }
        Ok(())
    }

    /// 全部卷总行数（状态栏）
    pub fn count_all(&self) -> rusqlite::Result<i64> {
        self.conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
    }

    pub fn count(&self, volume_id: i64) -> rusqlite::Result<i64> {
        self.conn.query_row(
            "SELECT COUNT(*) FROM files WHERE volume_id=?1",
            params![volume_id],
            |r| r.get(0),
        )
    }

    /// USN 增量：单行 upsert（重命名/修改场景）
    pub fn upsert(&self, volume_id: i64, r: &Row) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO files(volume_id,frn,parent_frn,name,attrs,size,mtime)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                volume_id,
                r.frn as i64,
                r.parent_frn as i64,
                r.name,
                if r.is_dir { 0x10 } else { 0x20 },
                r.size as i64,
                r.mtime as i64
            ],
        )?;
        Ok(())
    }

    /// USN 增量：删除（引用计数语义在上层判断，存储层只管行）
    pub fn delete(&self, volume_id: i64, frn: u64) -> rusqlite::Result<usize> {
        self.conn.execute(
            "DELETE FROM files WHERE volume_id=?1 AND frn=?2",
            params![volume_id, frn as i64],
        )
    }

    /// FR-09：删除整棵子树（目录删除）——BFS 收集全部后代 FRN 后单事务批量删
    pub fn delete_subtree(&self, volume_id: i64, root_frn: u64) -> rusqlite::Result<usize> {
        let mut all = vec![root_frn];
        let mut i = 0usize;
        while i < all.len() {
            let mut stmt = self.conn.prepare(
                "SELECT frn FROM files WHERE volume_id=?1 AND parent_frn=?2",
            )?;
            let children: Vec<u64> = {
                let mut out = Vec::new();
                let mut rows = stmt.query(params![volume_id, all[i] as i64])?;
                while let Some(r) = rows.next()? {
                    out.push(r.get::<_, i64>(0)? as u64);
                }
                out
            };
            drop(stmt);
            all.extend(children);
            i += 1;
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut n = 0usize;
        {
            let mut stmt = tx.prepare("DELETE FROM files WHERE volume_id=?1 AND frn=?2")?;
            for f in &all {
                n += stmt.execute(params![volume_id, *f as i64])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// 游标持久化：journal_id + next_usn（断点续传的锚，随 volumes 表按卷独立）
    pub fn set_cursor(&self, volume_id: i64, journal_id: u64, next_usn: u64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE volumes SET journal_id=?1, next_usn=?2 WHERE id=?3",
            params![journal_id as i64, next_usn as i64, volume_id],
        )?;
        Ok(())
    }

    pub fn cursor(&self, volume_id: i64) -> rusqlite::Result<(u64, u64)> {
        self.conn.query_row(
            "SELECT journal_id, next_usn FROM volumes WHERE id=?1",
            params![volume_id],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )
    }

    /// 已索引卷清单（root + volume_id + 行数）
    pub fn list_volumes(&self) -> rusqlite::Result<Vec<(i64, String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT v.id, v.root,
                    (SELECT COUNT(*) FROM files f WHERE f.volume_id = v.id)
             FROM volumes v ORDER BY v.id",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.push((r.get(0)?, r.get(1)?, r.get(2)?));
        }
        Ok(out)
    }

    /// 目录浏览：按 parent_frn 列出直接子项（目录在前，各按名称排序）。
    /// count 列 = 目录的直接子项数（一次相关子查询聚合，消灭 N+1）
    pub fn list_children_counts(
        &self,
        volume_id: i64,
        parent_frn: u64,
    ) -> rusqlite::Result<Vec<(Row, Option<i64>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.frn,f.parent_frn,f.name,f.attrs,f.size,f.mtime,
                    (SELECT COUNT(*) FROM files c WHERE c.volume_id=f.volume_id AND c.parent_frn=f.frn)
             FROM files f
             WHERE f.volume_id=?1 AND f.parent_frn=?2
             ORDER BY (f.attrs & 0x10) DESC, f.name COLLATE BINARY ASC",
        )?;
        let mut rows = stmt.query(params![volume_id, parent_frn as i64])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push((
                Row {
                    frn: r.get::<_, i64>(0)? as u64,
                    parent_frn: r.get::<_, i64>(1)? as u64,
                    name: r.get(2)?,
                    is_dir: r.get::<_, i64>(3)? & 0x10 != 0,
                    size: r.get::<_, i64>(4)? as u64,
                    mtime: r.get::<_, i64>(5)? as u64,
                },
                r.get::<_, Option<i64>>(6)?,
            ));
        }
        Ok(out)
    }

    /// 单项信息（路径重建：已知 FRN 取 parent + 名称）
    pub fn get(&self, volume_id: i64, frn: u64) -> rusqlite::Result<Option<Row>> {
        let mut stmt = self.conn.prepare(
            "SELECT frn,parent_frn,name,attrs,size,mtime FROM files WHERE volume_id=?1 AND frn=?2",
        )?;
        let mut out = None;
        let mut rows = stmt.query(params![volume_id, frn as i64])?;
        if let Some(r) = rows.next()? {
            out = Some(Row {
                frn: r.get::<_, i64>(0)? as u64,
                parent_frn: r.get::<_, i64>(1)? as u64,
                name: r.get(2)?,
                is_dir: r.get::<_, i64>(3)? & 0x10 != 0,
                size: r.get::<_, i64>(4)? as u64,
                mtime: r.get::<_, i64>(5)? as u64,
            });
        }
        Ok(out)
    }

    /// path→FRN 反查：从卷根逐段下探（每段一次 parent 索引查询，千万级稳定）。
    /// path 形如 "D:\工作\产品"；返回末端目录的 FRN（不存在返回 Ok(None)）
    pub fn frn_by_path(&self, volume_id: i64, root: &str, path: &str) -> rusqlite::Result<Option<u64>> {
        Ok(self.path_chain(volume_id, root, path)?.last().map(|c| c.frn))
    }

    /// path→整链（每级 FRN+name，含中间目录；卷根不包含）。
    /// 供前端资源管理器式路径条逐级回跳
    // ---------- FR-11 空间分析：三个聚合查询（全 SQL，523 万行实测 <100ms 级） ----------

    /// 大文件 Top N（跨卷/单卷；排除目录）
    pub fn top_files(
        &self,
        volume_id: Option<i64>,
        limit: u32,
    ) -> rusqlite::Result<Vec<(Row, i64)>> {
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
            ));
        }
        Ok(out)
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

    pub fn path_chain(&self, volume_id: i64, root: &str, path: &str) -> rusqlite::Result<Vec<PathSeg>> {
        let norm = path.trim().trim_end_matches(['\\', '/']).to_string();
        let root_norm = root.trim_end_matches(['\\', ':']);
        let rel = norm
            .strip_prefix(root_norm)
            .map(|s| s.trim_start_matches(['\\', ':', '/']))
            .unwrap_or(&norm);
        let mut chain = Vec::new();
        let mut parent = 0u64;
        for seg in rel.split(['\\', '/']).filter(|s| !s.is_empty()) {
            let mut stmt = self.conn.prepare(
                "SELECT frn,name FROM files
                 WHERE volume_id=?1 AND parent_frn=?2 AND name=?3 COLLATE NOCASE LIMIT 1",
            )?;
            let row: Option<(i64, String)> = stmt
                .query_row(params![volume_id, parent as i64, seg], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get(1)?))
                })
                .ok();
            match row {
                Some((frn, name)) => {
                    parent = frn as u64;
                    chain.push(PathSeg { frn: parent, name });
                }
                None => return Ok(Vec::new()), // 任一段缺失 = 路径无效
            }
        }
        Ok(chain)
    }
}
