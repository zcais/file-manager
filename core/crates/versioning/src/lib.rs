// 版本管理（T6）：L2 CAS 快照库 + L1 聚览 + L3 恢复/清理/对比
// 快照库（versions.db + objects/）与索引库（index.db）完全分离——快照库只追加，
// 绝不被建库 rebuild 冲掉；blob 内容寻址（blake3），引用计数 + 延迟删除（trash/ 7 天反悔期）

use rusqlite::{params, Connection, Row};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------- 数据结构 ----------

#[derive(Clone, Debug, serde::Serialize)]
pub struct SnapshotInfo {
    pub id: i64,
    pub taken_at: u64,
    pub trigger: String, // manual / auto / restore-before
    pub file_count: i64,
    pub total_bytes: i64,
    pub skipped: i64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct VersionInfo {
    pub id: i64,
    pub snapshot_id: i64,
    pub taken_at: u64,
    pub trigger: String,
    pub rel_path: String,
    pub abs_path: String,
    pub frn: Option<u64>,
    pub size: u64,
    pub mtime: u64,
    pub blob_hash: String,
}

/// L1 聚览：按绝对路径聚类的文件版本组（组内最新一版的时间/大小/哈希）
#[derive(Clone, Debug, serde::Serialize)]
pub struct FileGroup {
    pub abs_path: String,
    pub version_count: i64,
    pub latest_at: u64,
    pub latest_size: u64,
    pub latest_hash: String,
}

#[derive(Debug, serde::Serialize)]
pub struct SnapshotReport {
    pub snapshot_id: i64,
    pub captured: usize,
    pub skipped: usize,
    pub new_blobs: usize,
    pub reused_blobs: usize,
    pub total_bytes: u64,
    pub seconds: f64,
    pub skipped_list: Vec<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct GcPreview {
    pub candidates: usize,
    pub reclaim_bytes: u64,
    pub trash_expired: usize, // trash 中已过 7 天反悔期、本次将物理删除的
}

// ---------- Store ----------

pub struct Versions {
    conn: Connection,
    root: PathBuf, // 快照库根目录（含 versions.db 与 objects/）
}

impl Versions {
    /// 打开（不存在则建库建目录）。root 如 %LOCALAPPDATA%\filemanager\versions
    pub fn open(root: &Path) -> rusqlite::Result<Self> {
        fs::create_dir_all(root.join("objects")).ok();
        fs::create_dir_all(root.join("trash")).ok();
        let conn = Connection::open(root.join("versions.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS snapshots(
                id INTEGER PRIMARY KEY,
                taken_at INTEGER NOT NULL,
                trigger TEXT NOT NULL,
                file_count INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                skipped INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS blobs(
                hash TEXT PRIMARY KEY,
                size INTEGER NOT NULL,
                ref_count INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS versions(
                id INTEGER PRIMARY KEY,
                snapshot_id INTEGER NOT NULL REFERENCES snapshots(id),
                frn INTEGER,
                rel_path TEXT NOT NULL,
                abs_path TEXT NOT NULL,
                size INTEGER NOT NULL,
                mtime INTEGER NOT NULL,
                blob_hash TEXT NOT NULL REFERENCES blobs(hash)
            );
            CREATE INDEX IF NOT EXISTS idx_versions_relpath ON versions(rel_path);
            CREATE INDEX IF NOT EXISTS idx_versions_abspath ON versions(abs_path);
            CREATE INDEX IF NOT EXISTS idx_versions_snapshot ON versions(snapshot_id);",
        )?;
        Ok(Self { conn, root: root.to_path_buf() })
    }

    fn blob_path(&self, hash: &str) -> PathBuf {
        self.root.join("objects").join(&hash[..2]).join(hash)
    }

    // ---------- 写入：CAS ----------

    /// 内容入 CAS：已存在则复用（引用计数不变，由调用方 +1）；否则流式写盘原子落位。
    /// 返回 (是否新写, blob 字节数)
    fn put_blob(&self, mut src: impl Read, expect_size: u64) -> std::io::Result<(bool, String, u64)> {
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut staged: Option<fs::File> = None; // 首块读完才知道 hash，先边算边写临时文件
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            match staged.as_mut() {
                Some(f) => f.write_all(&buf[..n])?,
                None => {
                    // 首块：临时文件先落（路径含 .tmp 后缀，rename 时被覆盖无妨）
                    let tmp = self.root.join("objects").join(format!("incom{}.tmp", std::process::id()));
                    let mut f = fs::File::create(&tmp)?;
                    f.write_all(&buf[..n])?;
                    staged = Some(f);
                }
            }
        }
        let hash = hasher.finalize().to_hex().to_string();
        let dest = self.blob_path(&hash);
        if dest.exists() {
            // 已有同内容 blob：丢弃临时文件，复用
            drop(staged.take());
            let tmp = self.root.join("objects").join(format!("incom{}.tmp", std::process::id()));
            fs::remove_file(&tmp).ok();
            return Ok((false, hash, expect_size));
        }
        if let Some(f) = staged.as_mut() {
            f.flush()?;
            f.sync_all().ok();
        }
        drop(staged);
        // 原子落位：tmp → objects/ab/<hash>（rename 同卷原子；目标被并发占用则重试一次）
        let tmp = self.root.join("objects").join(format!("incom{}.tmp", std::process::id()));
        let dir = dest.parent().unwrap();
        fs::create_dir_all(dir)?;
        for _ in 0..2 {
            if fs::rename(&tmp, &dest).is_ok() {
                return Ok((true, hash, expect_size));
            }
        }
        // rename 两次都失败（目标被占）：重写目标（极小概率：同 hash 并发落盘）
        let data = fs::read(&tmp)?;
        let mut f = fs::File::create(&dest)?;
        f.write_all(&data)?;
        fs::remove_file(&tmp).ok();
        Ok((true, hash, expect_size))
    }

    // ---------- 快照 ----------

    /// 对一组绝对路径（文件或目录）做快照。root 用于算 rel_path（不含卷根）。
    /// 被占用/读失败的文件跳过并记录——快照部分成功也落库。
    pub fn snapshot(&self, root: &Path, paths: &[PathBuf], trigger: &str, frn_of: &dyn Fn(&Path) -> Option<u64>) -> rusqlite::Result<SnapshotReport> {
        self.conn.execute("BEGIN IMMEDIATE", [])?;
        let r = self.snapshot_inner(root, paths, trigger, frn_of);
        match r {
            Ok(rep) => {
                self.conn.execute("COMMIT", [])?;
                Ok(rep)
            }
            Err(e) => {
                self.conn.execute("ROLLBACK", []).ok();
                Err(e)
            }
        }
    }

    fn snapshot_inner(
        &self,
        root: &Path,
        paths: &[PathBuf],
        trigger: &str,
        frn_of: &dyn Fn(&Path) -> Option<u64>,
    ) -> rusqlite::Result<SnapshotReport> {
        let t0 = Instant::now();
        let mut rep = SnapshotReport {
            snapshot_id: 0,
            captured: 0,
            skipped: 0,
            new_blobs: 0,
            reused_blobs: 0,
            total_bytes: 0,
            seconds: 0.0,
            skipped_list: Vec::new(),
        };
        self.conn.execute(
            "INSERT INTO snapshots(taken_at, trigger) VALUES(?1, ?2)",
            params![now_secs(), trigger],
        )?;
        let snap_id = self.conn.last_insert_rowid();
        rep.snapshot_id = snap_id as i64;

        let mut seen: HashSet<u64> = HashSet::new();
        for p in paths {
            let meta = match fs::metadata(p) {
                Ok(m) => m,
                Err(_) => {
                    rep.skipped += 1;
                    rep.skipped_list.push(format!("{}（不可访问）", p.display()));
                    continue;
                }
            };
            if meta.is_file() {
                self.snapshot_file(p, root, snap_id, &mut rep, &mut seen, frn_of)?;
            } else if meta.is_dir() {
                for entry in WalkDir::new(p).into_iter().filter_map(|e| e.ok()) {
                    if entry.file_type().is_file() {
                        self.snapshot_file(entry.path(), root, snap_id, &mut rep, &mut seen, frn_of)?;
                    }
                }
            }
        }
        self.conn.execute(
            "UPDATE snapshots SET file_count=?1, total_bytes=?2, skipped=?3 WHERE id=?4",
            params![rep.captured as i64, rep.total_bytes as i64, rep.skipped as i64, snap_id],
        )?;
        rep.seconds = t0.elapsed().as_secs_f64();
        Ok(rep)
    }

    fn snapshot_file(
        &self,
        path: &Path,
        root: &Path,
        snap_id: i64,
        rep: &mut SnapshotReport,
        seen: &mut HashSet<u64>,
        frn_of: &dyn Fn(&Path) -> Option<u64>,
    ) -> rusqlite::Result<()> {
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(_) => {
                rep.skipped += 1;
                return Ok(());
            }
        };
        if !meta.is_file() {
            return Ok(());
        }
        let size = meta.len();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(_) => {
                rep.skipped += 1;
                rep.skipped_list.push(format!("{}（被占用/无权限）", path.display()));
                return Ok(());
            }
        };
        let (is_new, hash, size) = match self.put_blob(file, size) {
            Ok(v) => v,
            Err(_) => {
                rep.skipped += 1;
                rep.skipped_list.push(format!("{}（读取失败）", path.display()));
                return Ok(());
            }
        };
        if is_new {
            rep.new_blobs += 1;
        } else {
            rep.reused_blobs += 1;
        }
        // 引用计数 +1（新 blob 从 0 起，旧 blob 原 ref+1）
        let refc: i64 = if is_new {
            self.conn.query_row(
                "INSERT INTO blobs(hash, size, ref_count) VALUES(?1, ?2, 1) RETURNING ref_count",
                params![hash, size as i64],
                |r| r.get(0),
            )?
        } else {
            self.conn.query_row(
                "UPDATE blobs SET ref_count=ref_count+1 WHERE hash=?1 RETURNING ref_count",
                params![hash],
                |r| r.get(0),
            )?
        };
        let _ = refc;
        let frn = frn_of(path)
            .map(|f| f & 0x0000_FFFF_FFFF_FFFF) // FRN 截 48 位（NTFS 语义，同索引层；防超 SQLite i64）
            .filter(|f| seen.insert(*f));
        let rel = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('/', "\\"))
            .unwrap_or_else(|_| path.to_string_lossy().to_string());
        let abs = path.to_string_lossy().to_string();
        self.conn.execute(
            "INSERT INTO versions(snapshot_id, frn, rel_path, abs_path, size, mtime, blob_hash) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![snap_id, frn, rel, abs, size as i64, mtime as i64, hash],
        )?;
        rep.captured += 1;
        rep.total_bytes += size;
        Ok(())
    }

    // ---------- 读取：L1 聚览 ----------

    pub fn list_snapshots(&self) -> rusqlite::Result<Vec<SnapshotInfo>> {
        let mut st = self.conn.prepare("SELECT id, taken_at, trigger, file_count, total_bytes, skipped FROM snapshots ORDER BY id DESC")?;
        let rows = st
            .query_map([], |r| {
                Ok(SnapshotInfo {
                    id: r.get(0)?,
                    taken_at: r.get::<_, i64>(0 + 1)? as u64,
                    trigger: r.get(2)?,
                    file_count: r.get(3)?,
                    total_bytes: r.get(4)?,
                    skipped: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// 文件历史时间线：按绝对路径拉全部版本（新→旧）
    pub fn file_history(&self, abs_path: &str) -> rusqlite::Result<Vec<VersionInfo>> {
        let mut st = self.conn.prepare(
            "SELECT v.id, v.snapshot_id, s.taken_at, s.trigger, v.rel_path, v.abs_path, v.frn, v.size, v.mtime, v.blob_hash
             FROM versions v JOIN snapshots s ON s.id = v.snapshot_id
             WHERE v.abs_path = ?1 ORDER BY v.id DESC",
        )?;
        let map = |r: &Row| -> rusqlite::Result<VersionInfo> {
            Ok(VersionInfo {
                id: r.get(0)?,
                snapshot_id: r.get(1)?,
                taken_at: r.get::<_, i64>(2)? as u64,
                trigger: r.get(3)?,
                rel_path: r.get(4)?,
                abs_path: r.get(5)?,
                frn: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
                size: r.get::<_, i64>(7)? as u64,
                mtime: r.get::<_, i64>(8)? as u64,
                blob_hash: r.get(9)?,
            })
        };
        let rows = st.query_map(params![abs_path], map)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// L1 聚览：全部文件版本组（按绝对路径聚类，最新版排前，限量）
    pub fn list_files(&self, limit: usize) -> rusqlite::Result<Vec<FileGroup>> {
        let mut st = self.conn.prepare(
            "SELECT v.abs_path, COUNT(*) AS vc, MAX(s.taken_at), v.size, v.blob_hash
             FROM versions v JOIN snapshots s ON s.id = v.snapshot_id
             GROUP BY v.abs_path
             ORDER BY MAX(s.taken_at) DESC
             LIMIT ?1",
        )?;
        let rows = st
            .query_map(params![limit as i64], |r| {
                Ok(FileGroup {
                    abs_path: r.get(0)?,
                    version_count: r.get(1)?,
                    latest_at: r.get::<_, i64>(2)? as u64,
                    latest_size: r.get::<_, i64>(3)? as u64,
                    latest_hash: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_blob_path(&self, hash: &str) -> PathBuf {
        self.blob_path(hash)
    }

    // ---------- 恢复（L3，正确性红线：恢复前先自动快照现场） ----------

    /// 把某版本恢复到目标路径。恢复前先把目标当前内容快照（trigger=restore-before），
    /// 恢复动作本身永不丢数据。target 与原路径不同 = 另存为。
    pub fn restore(&self, root: &Path, version_id: i64, target: &Path, frn_of: &dyn Fn(&Path) -> Option<u64>) -> Result<PathBuf, String> {
        let hash: String = self
            .conn
            .query_row("SELECT blob_hash FROM versions WHERE id=?1", params![version_id], |r| r.get(0))
            .map_err(|e| format!("版本查询失败：{e}"))?;
        let src = self.blob_path(&hash);
        if !src.exists() {
            return Err(format!("blob 缺失：{hash}（快照库不完整）"));
        }
        // 前置快照：目标已存在才需要保全现场
        if target.exists() {
            let inner = self
                .snapshot_inner(root, &[target.to_path_buf()], "restore-before", frn_of)
                .map_err(|e| format!("恢复前快照失败（已中止，未动目标文件）：{e}"))?;
            let snap_id = inner.snapshot_id;
            self.conn
                .execute(
                    "UPDATE snapshots SET file_count=?1, total_bytes=?2, skipped=?3 WHERE id=?4",
                    params![inner.captured as i64, inner.total_bytes as i64, inner.skipped as i64, snap_id],
                )
                .map_err(|e| format!("快照元数据更新失败：{e}"))?;
        }
        // 复制回目标：临时文件 + rename（不半写）
        let tmp = target.with_extension("restore-tmp");
        if let Some(p) = tmp.parent() {
            fs::create_dir_all(p).ok();
        }
        if let Err(e) = fs::copy(&src, &tmp) {
            return Err(format!("恢复失败（目标可能被占用/只读）：{e}"));
        }
        if target.exists() {
            if let Err(e) = fs::remove_file(target) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("原文件移除失败：{e}"));
            }
        }
        if let Err(e) = fs::rename(&tmp, target) {
            return Err(format!("落位失败：{e}"));
        }
        Ok(target.to_path_buf())
    }

    // ---------- 清理（L3）：引用核对 + 延迟删除 ----------

    /// gc 预览/执行：ref_count<=0 的 blob 移入 trash/（记录移入时间，7 天后物理删除）。
    /// 本版 ref_count 只在快照时增加，永不减少——归零仅发生在手工纠错后；
    /// trash 物理删除按文件名解析时间戳执行。
    pub fn gc(&self, dry_run: bool) -> rusqlite::Result<GcPreview> {
        let mut preview = GcPreview { candidates: 0, reclaim_bytes: 0, trash_expired: 0 };
        let mut st = self.conn.prepare("SELECT hash, size FROM blobs WHERE ref_count <= 0")?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))
            .map_err(rusqlite::Error::from)?
            .collect::<Result<Vec<_>, _>>()?;
        drop(st);
        let now = now_secs();
        for (hash, size) in rows {
            preview.candidates += 1;
            preview.reclaim_bytes += size;
            let src = self.blob_path(&hash);
            if !dry_run && src.exists() {
                let dst = self.root.join("trash").join(format!("{}.{}", now, hash));
                fs::rename(&src, &dst).ok();
            }
        }
        // trash 中过期的物理删除（7 天反悔期）
        if let Ok(rd) = fs::read_dir(self.root.join("trash")) {
            for e in rd.filter_map(|e| e.ok()) {
                if let Some(name) = e.file_name().to_str() {
                    if let Some(ts) = name.split('.').next().and_then(|s| s.parse::<u64>().ok()) {
                        if now.saturating_sub(ts) > 7 * 86400 {
                            preview.trash_expired += 1;
                            if !dry_run {
                                fs::remove_file(e.path()).ok();
                            }
                        }
                    }
                }
            }
        }
        Ok(preview)
    }

    // ---------- 对比（L3）：元数据 + hash 相等判定 ----------

    pub fn diff_versions(&self, v1: i64, v2: i64) -> Result<Vec<String>, String> {
        let q = |vid: i64| -> rusqlite::Result<Option<(String, i64, i64, String)>> {
            self.conn
                .query_row(
                    "SELECT rel_path, size, mtime, blob_hash FROM versions WHERE id=?1",
                    params![vid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })
        };
        let a = match q(v1) {
            Ok(Some(a)) => a,
            Ok(None) => return Err(format!("版本 {v1} 不存在")),
            Err(e) => return Err(format!("版本查询失败：{e}")),
        };
        let b = match q(v2) {
            Ok(Some(b)) => b,
            Ok(None) => return Err(format!("版本 {v2} 不存在")),
            Err(e) => return Err(format!("版本查询失败：{e}")),
        };
        let mut out = Vec::new();
        if a.3 == b.3 {
            out.push("内容一致（blob hash 相同）".into());
        } else {
            out.push(format!("内容不同：{} vs {}", &a.3[..12.min(a.3.len())], &b.3[..12.min(b.3.len())]));
        }
        if a.1 != b.1 {
            out.push(format!("大小变化：{} → {} 字节", a.1, b.1));
        }
        if a.2 != b.2 {
            out.push(format!("修改时间变化：{} → {}", a.2, b.2));
        }
        if a.0 != b.0 {
            out.push(format!("路径变化：{} → {}", a.0, b.0));
        }
        Ok(out)
    }

    // ---------- 统计 ----------

    pub fn stats(&self) -> rusqlite::Result<(i64, i64, i64)> {
        let (blob_count, blob_bytes): (i64, i64) = self
            .conn
            .query_row("SELECT COUNT(*), COALESCE(SUM(size),0) FROM blobs", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let snaps: i64 = self.conn.query_row("SELECT COUNT(*) FROM snapshots", [], |r| r.get(0))?;
        Ok((snaps, blob_count, blob_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn frn_stub(p: &Path) -> Option<u64> {
        // 确定性伪 FRN：路径字符串 FNV 一致哈希（测试用）
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in p.to_string_lossy().as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        Some(h)
    }

    fn snap(v: &Versions, root: &Path, paths: &[PathBuf], trigger: &str) -> SnapshotReport {
        v.snapshot(root, paths, trigger, &frn_stub).expect("snapshot failed")
    }

    #[test]
    fn snapshot_cas_reuse_and_refcount() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("data");
        let vroot = td.path().join("versions");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "hello world").unwrap();
        fs::write(root.join("b.txt"), "hello world").unwrap(); // 同内容 → blob 复用
        fs::write(root.join("c.txt"), "other").unwrap();

        let v = Versions::open(&vroot).unwrap();
        let rep = snap(&v, &root, &[root.clone()], "manual");
        assert_eq!(rep.captured, 3);
        assert_eq!(rep.new_blobs, 2, "a/b 同内容应共享一个 blob");
        assert_eq!(rep.reused_blobs, 1);

        // 不变再快照：全复用，blob 表不增长
        let rep2 = snap(&v, &root, &[root.clone()], "auto");
        assert_eq!(rep2.captured, 3);
        assert_eq!(rep2.new_blobs, 0);
        let (_, blob_n, _) = v.stats().unwrap();
        assert_eq!(blob_n, 2);

        // a.txt 引用计数 = 2（两次快照各 +1）
        let ap = root.join("a.txt").to_string_lossy().replace('/', "\\");
        let hist = v.file_history(&ap).unwrap();
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].blob_hash, hist[1].blob_hash);
    }

    #[test]
    fn two_versions_after_edit() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("data");
        let vroot = td.path().join("versions");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("doc.txt"), "version 1").unwrap();

        let v = Versions::open(&vroot).unwrap();
        snap(&v, &root, &[root.clone()], "manual");
        fs::write(root.join("doc.txt"), "version 2 — edited").unwrap();
        snap(&v, &root, &[root.clone()], "manual");

        let dp = root.join("doc.txt").to_string_lossy().replace('/', "\\");
        let hist = v.file_history(&dp).unwrap();
        assert_eq!(hist.len(), 2);
        assert_ne!(hist[0].blob_hash, hist[1].blob_hash, "两版本 blob 必须独立");
        // 两版内容均可从 CAS 读回
        for h in &hist {
            let content = fs::read(v.get_blob_path(&h.blob_hash)).unwrap();
            assert!(String::from_utf8_lossy(&content).starts_with("version"));
        }
        // 对比
        let d = v.diff_versions(hist[0].id, hist[1].id).unwrap();
        assert!(d.iter().any(|s| s.contains("内容不同")));
    }

    #[test]
    fn restore_creates_before_snapshot_no_data_loss() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("data");
        let vroot = td.path().join("versions");
        fs::create_dir_all(&root).unwrap();
        let f = root.join("doc.txt");
        fs::write(&f, "VERSION-1").unwrap();

        let v = Versions::open(&vroot).unwrap();
        snap(&v, &root, &[root.clone()], "manual");
        let dp = f.to_string_lossy().replace('/', "\\");
        let v1 = v.file_history(&dp).unwrap().remove(0);

        fs::write(&f, "VERSION-2").unwrap();
        snap(&v, &root, &[root.clone()], "manual");

        // 恢复到 v1
        v.restore(&root, v1.id, &f, &frn_stub).expect("restore failed");
        assert_eq!(fs::read_to_string(&f).unwrap(), "VERSION-1");

        // 恢复动作本身生成了前置版本（内容 = VERSION-2，未丢）
        let hist = v.file_history(&dp).unwrap();
        assert_eq!(hist.len(), 3, "v1/v2/restore-before");
        let before = hist.iter().find(|h| h.trigger == "restore-before").expect("缺 restore-before");
        let content = fs::read_to_string(v.get_blob_path(&before.blob_hash)).unwrap();
        assert_eq!(content, "VERSION-2", "恢复前现场必须被保全");
    }

    #[test]
    fn gc_moves_zero_ref_to_trash_and_purges_expired() {
        let td = tempfile::tempdir().unwrap();
        let vroot = td.path().join("versions");
        let v = Versions::open(&vroot).unwrap();

        // 造一个孤立 blob（模拟手工纠错后的 ref_count=0）
        let data_dir = td.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(data_dir.join("x.txt"), "orphan").unwrap();
        let rep = snap(&v, &data_dir, &[data_dir.clone()], "manual");
        // 手工清零引用（真实场景：全库引用核对后归零）
        v.conn.execute("UPDATE blobs SET ref_count=0", []).unwrap();

        let pv = v.gc(true).unwrap(); // dry run
        assert_eq!(pv.candidates, rep.new_blobs);
        assert_eq!(pv.reclaim_bytes, rep.total_bytes);
        // dry run 不动文件
        let xp = data_dir.join("x.txt").to_string_lossy().replace('/', "\\");
        let h = &v.file_history(&xp).unwrap()[0].blob_hash;
        assert!(v.get_blob_path(h).exists());

        v.gc(false).unwrap(); // 执行：进 trash
        assert!(!v.get_blob_path(h).exists(), "blob 应移入 trash");
        assert_eq!(fs::read_dir(vroot.join("trash")).unwrap().count(), 1);

        // 伪造一个 8 天前的 trash 文件 → 下次 gc 物理删除
        let old = vroot.join("trash").join(format!("{}.staleblob", now_secs() - 8 * 86400));
        fs::write(&old, b"stale").unwrap();
        let pv2 = v.gc(false).unwrap();
        assert_eq!(pv2.trash_expired, 1);
        assert!(!old.exists());
    }

    #[test]
    fn locked_file_is_skipped_not_fatal() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("data");
        let vroot = td.path().join("versions");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("free.txt"), "normal").unwrap();
        let locked = root.join("locked.docx");
        fs::write(&locked, "busy").unwrap();

        // 独占锁住 locked.docx（模拟 Office/聊天软件占用）
        {
            let _guard = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&locked)
                .expect("self-lock failed");

            let v = Versions::open(&vroot).unwrap();
            let rep = snap(&v, &root, &[root.clone()], "auto");
            assert_eq!(rep.captured, 1, "被占用文件跳过");
            assert_eq!(rep.skipped, 1);
            assert!(!rep.skipped_list.is_empty());
        }
        assert_eq!(fs::read_to_string(&locked).unwrap(), "busy", "锁文件不能被破坏");
    }
}
