// FR 去重模块：重复文件扫描（size → 前 4KB 哈希 → 全量 blake3 三阶段收敛）
// + 硬链接化（同卷 NTFS：先建链后替换，MoveFileEx REPLACE_EXISTING 近似原子，原地写防护）。
// 全程以磁盘真相为准（索引可能滞后）；数据仅在内容确认一致后才被替换。
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug)]
pub struct DupPath {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: u64,
}

pub struct DupGroup {
    pub hash: String,
    pub size: u64,
    pub paths: Vec<DupPath>,
}

pub struct ScanReport {
    pub scanned: usize,
    pub bytes_hashed: u64,
    pub seconds: f64,
    pub groups: Vec<DupGroup>,
}

pub struct LinkResult {
    pub linked: Vec<String>,
    pub failed: Vec<(String, String)>,
}

struct FileMeta {
    path: PathBuf,
    size: u64,
    mtime: u64,
}

/// 扫描多个根目录（递归），返回内容相同的文件组（组内 ≥2 个路径）。
/// 跳过空文件（size=0 无去重收益）。progress 每阶段回调（阶段名, 候选组数）。
pub fn scan(roots: &[PathBuf], progress: &mut dyn FnMut(&str, usize)) -> std::io::Result<ScanReport> {
    let t0 = Instant::now();
    let mut scanned = 0usize;
    let mut by_size: HashMap<u64, Vec<FileMeta>> = HashMap::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(root).follow_links(false) {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(md) = entry.metadata() else { continue };
            let size = md.len();
            if size == 0 {
                continue;
            }
            scanned += 1;
            by_size.entry(size).or_default().push(FileMeta {
                path: entry.into_path(),
                size,
                mtime: mtime_of(&md),
            });
        }
    }
    progress("walk", scanned);

    // 阶段 1：size 分组 → 前 4KB 哈希
    let mut by_prefix: HashMap<u64, Vec<FileMeta>> = HashMap::new();
    let mut size_candidates = 0usize;
    for (_, mut metas) in by_size {
        if metas.len() < 2 {
            continue;
        }
        size_candidates += 1;
        for m in metas.drain(..) {
            if let Ok(h) = hash_prefix(&m.path) {
                by_prefix.entry(u64::from_be_bytes(h)).or_default().push(m);
            }
        }
    }
    progress("prefix", size_candidates);

    // 阶段 2：全量 blake3
    let mut by_full: HashMap<String, (u64, Vec<(PathBuf, u64)>)> = HashMap::new();
    for (_, metas) in by_prefix {
        if metas.len() < 2 {
            continue;
        }
        for m in metas {
            if let Ok(h) = hash_full(&m.path) {
                by_full.entry(h).or_insert((m.size, Vec::new())).1.push((m.path, m.mtime));
            }
        }
    }

    let mut groups = Vec::new();
    let mut bytes_hashed = 0u64;
    for (hash, (size, mut paths)) in by_full {
        if paths.len() < 2 {
            continue;
        }
        bytes_hashed += size * paths.len() as u64;
        paths.sort_by(|a, b| a.0.cmp(&b.0));
        groups.push(DupGroup {
            hash,
            size,
            paths: paths
                .into_iter()
                .map(|(p, mt)| DupPath { path: p, size, mtime: mt })
                .collect(),
        });
    }
    groups.sort_by(|a, b| b.size.cmp(&a.size));
    progress("full", groups.len());
    Ok(ScanReport {
        scanned,
        bytes_hashed,
        seconds: t0.elapsed().as_secs_f64(),
        groups,
    })
}

/// 把组内除 keep 外的路径硬链接化到 keep 的内容。
/// keep/dups 携带扫描时的 size/mtime 作为防护基线：
/// 流程（每条 dup）：① 重新 stat，与基线不一致（原地写入）→ 跳过
/// ② CreateHardLinkW(dup 同目录临时名 → keep)：先建链，数据已双名
/// ③ MoveFileExW REPLACE_EXISTING：临时名原子替换 dup 名（≈先删后搬）
/// ③ 失败则删除临时链接，dup 原样保留——任何一步失败都不丢数据。
pub fn hardlink_group(keep: &DupPath, dups: &[DupPath]) -> LinkResult {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateHardLinkW(
            newlink: *const u16,
            existing: *const u16,
            attrs: *mut std::ffi::c_void,
        ) -> i32;
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
        fn DeleteFileW(file: *const u16) -> i32;
    }
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    let wide = |s: &Path| -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    };
    let keep_w = wide(&keep.path);
    let mut result = LinkResult {
        linked: Vec::new(),
        failed: Vec::new(),
    };
    // keep 自身防护：keep 是要保全的源，若它扫描后已被原地改写，整组放弃
    let keep_ok = fs::metadata(&keep.path).ok().map(|md| md.len() == keep.size && mtime_of(&md) == keep.mtime);
    if keep_ok != Some(true) {
        for d in dups {
            result.failed.push((d.path.to_string_lossy().to_string(), "keep 内容在扫描后已变化，整组放弃".into()));
        }
        return result;
    }
    for d in dups {
        let dup = &d.path;
        let dup_s = dup.to_string_lossy().to_string();
        // ① 原地写防护：重新 stat，size 或 mtime 与扫描时不一致 → 内容已变，跳过
        let stat_ok = fs::metadata(dup).ok().map(|md| md.len() == d.size && mtime_of(&md) == d.mtime);
        if stat_ok != Some(true) {
            result.failed.push((dup_s, "内容在扫描后已变化，跳过（原地写防护）".into()));
            continue;
        }
        // ② 先建链：dup 同目录临时名 → keep 内容
        let tmp = tmp_link_path(dup);
        let tmp_w = wide(&tmp);
        let ok = unsafe { CreateHardLinkW(tmp_w.as_ptr(), keep_w.as_ptr(), std::ptr::null_mut()) };
        if ok == 0 {
            result.failed.push((dup_s, "CreateHardLink 失败（跨卷或文件系统不支持）".into()));
            continue;
        }
        // ③ 原子替换：temp → dup
        let dup_w = wide(dup);
        let moved = unsafe { MoveFileExW(tmp_w.as_ptr(), dup_w.as_ptr(), MOVEFILE_REPLACE_EXISTING) };
        if moved != 0 {
            result.linked.push(dup_s);
        } else {
            unsafe { DeleteFileW(tmp_w.as_ptr()) };
            result.failed.push((dup_s, "替换失败（目标被占用？），原文件保留".into()));
        }
    }
    result
}

fn tmp_link_path(dup: &Path) -> PathBuf {
    let name = dup.file_name().and_then(|n| n.to_str()).unwrap_or("dup");
    let dir = dup.parent().unwrap_or(Path::new("."));
    for i in 0..100u32 {
        let cand = dir.join(format!(".{name}.linktmp{i}"));
        if !cand.exists() {
            return cand;
        }
    }
    dir.join(format!(".{name}.linktmp{}", std::process::id()))
}

fn hash_prefix(p: &Path) -> std::io::Result<[u8; 8]> {
    use std::io::Read;
    let mut f = fs::File::open(p)?;
    let mut buf = vec![0u8; 4096];
    let mut read = 0usize;
    loop {
        let n = f.read(&mut buf[read..])?;
        if n == 0 {
            break;
        }
        read += n;
        if read == buf.len() {
            break;
        }
    }
    let h = blake3::hash(&buf[..read]);
    let mut out = [0u8; 8];
    out.copy_from_slice(&h.as_bytes()[..8]);
    Ok(out)
}

fn hash_full(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = fs::File::open(p)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn mtime_of(md: &fs::Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    md.last_write_time()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dedupe-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn scan_finds_content_groups_and_skips_unique() {
        let d = tmpdir("scan");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("a.txt"), b"HELLO-DUP-CONTENT").unwrap();
        fs::write(d.join("sub/b.txt"), b"HELLO-DUP-CONTENT").unwrap();
        fs::write(d.join("sub/c.txt"), b"unique").unwrap();
        fs::write(d.join("empty.txt"), b"").unwrap();
        let mut phases: Vec<(String, usize)> = Vec::new();
        let rep = scan(&[d.clone()], &mut |phase, n| phases.push((phase.to_string(), n))).unwrap();
        assert_eq!(rep.groups.len(), 1, "只有内容相同的一组：{:?}", rep.groups.iter().map(|g| &g.paths).collect::<Vec<_>>());
        let g = &rep.groups[0];
        assert_eq!(g.paths.len(), 2);
        assert_eq!(g.size, 17);
        assert!(rep.scanned >= 3);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hardlink_replaces_dup_and_content_survives() {
        let d = tmpdir("link");
        let keep = d.join("keep.bin");
        let dup = d.join("dup.bin");
        fs::write(&keep, b"SAME-BYTES-0123456789").unwrap();
        fs::write(&dup, b"SAME-BYTES-0123456789").unwrap();
        let rep = scan(&[d.clone()], &mut |_, _| {}).unwrap();
        assert_eq!(rep.groups.len(), 1);
        let g = &rep.groups[0];
        let r = hardlink_group(&g.paths[0], &g.paths[1..]);
        assert!(r.failed.is_empty(), "失败：{:?}", r.failed);
        assert_eq!(r.linked.len(), 1);
        // 替换后 dup 路径内容 = keep 内容
        assert_eq!(fs::read(&dup).unwrap(), b"SAME-BYTES-0123456789");
        assert_eq!(fs::read(&keep).unwrap(), b"SAME-BYTES-0123456789");
        // 无残留临时文件
        let leftovers: Vec<_> = fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(leftovers.len(), 2, "不应有临时残留：{leftovers:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hardlink_protects_changed_file() {
        let d = tmpdir("protect");
        // 命名保证被改写的文件不是字典序第一（扫描分组 keep 取 paths[0]）
        let keep = d.join("a-keep.txt");
        let dup = d.join("z-dup.txt");
        fs::write(&keep, b"content-v1").unwrap();
        fs::write(&dup, b"content-v1").unwrap();
        let rep = scan(&[d.clone()], &mut |_, _| {}).unwrap();
        let g = &rep.groups[0];
        // 扫描后原地改写 dup → 防护必须拒绝
        fs::write(&dup, b"content-CHANGED!").unwrap();
        let r = hardlink_group(&g.paths[0], &g.paths[1..]);
        assert!(r.linked.is_empty());
        assert_eq!(r.failed.len(), 1);
        assert_eq!(fs::read(&dup).unwrap(), b"content-CHANGED!", "被改写的文件必须原样保留");
        let _ = fs::remove_dir_all(&d);
    }
}
