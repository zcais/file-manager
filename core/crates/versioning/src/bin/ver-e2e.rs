// 版本管理端到端验收（层1，无 GUI）：真实文件 + 真实 CAS + 真实 SQLite
// 链路：快照 v1 → 修改 → 快照 v2 → 恢复 v1 → 断言内容与防丢快照
use std::fs;
use std::path::PathBuf;

fn main() {
    let base = std::env::temp_dir().join("ver-e2e");
    let _ = fs::remove_dir_all(&base);
    let doc = base.join("doc");
    fs::create_dir_all(&doc).unwrap();
    let f = doc.join("note.txt");
    let vroot = base.join("versions");

    println!("== versioning E2E：快照→改→再快照→恢复→防丢 ==");
    println!("数据目录：{}", base.display());

    fs::write(&f, "VERSION-1 content\n").unwrap();
    let v = versioning::Versions::open(&vroot).unwrap();

    // 快照 v1（手动）
    let r1 = v
        .snapshot(&doc, &[doc.clone()], "manual", &|_| None)
        .expect("snapshot v1");
    println!("快照#{}：captured={} new_blobs={} {:.1}s", r1.snapshot_id, r1.captured, r1.new_blobs, r1.seconds);

    // 修改 → 快照 v2（自动语义）
    fs::write(&f, "VERSION-2 edited\n").unwrap();
    let r2 = v
        .snapshot(&doc, &[doc.clone()], "auto", &|_| None)
        .expect("snapshot v2");
    println!("快照#{}：captured={} new_blobs={} reused={}", r2.snapshot_id, r2.captured, r2.new_blobs, r2.reused_blobs);
    assert_eq!(r2.reused_blobs, 0, "内容变了，不能复用 blob");
    assert_eq!(r2.new_blobs, 1, "v2 应新写一个 blob");

    // 同内容重复快照 → 全复用（CAS 去重）
    let r3 = v
        .snapshot(&doc, &[doc.clone()], "auto", &|_| None)
        .expect("snapshot v3");
    assert_eq!(r3.new_blobs, 0, "同内容不应新写 blob");
    println!("快照#{}（内容未变）：reused={}（CAS 复用验证 ✅）", r3.snapshot_id, r3.reused_blobs);

    // L1 历史
    let ap = f.to_string_lossy().replace('/', "\\");
    let hist = v.file_history(&ap).unwrap();
    println!("文件历史：{} 条（期望 3）", hist.len());
    assert_eq!(hist.len(), 3);

    // 恢复到 v1（历史按新→旧，末条即 v1）
    let v1 = hist.last().unwrap().clone();
    let restored = v.restore(&doc, v1.id, &f, &|_| None).expect("restore");
    let content = fs::read_to_string(&restored).unwrap();
    println!("恢复 v{} → {}：内容 = {:?}", v1.id, restored.display(), content.trim());
    assert_eq!(content, "VERSION-1 content\n", "恢复后内容必须等于 v1");

    // 防丢：恢复动作自动生成 restore-before 版本，现场（v2 内容）不丢
    let hist2 = v.file_history(&ap).unwrap();
    assert_eq!(hist2.len(), 4, "恢复后应新增 restore-before 版本");
    let before = hist2.iter().find(|h| h.trigger == "restore-before").expect("缺 restore-before");
    let kept = fs::read_to_string(v.get_blob_path(&before.blob_hash)).unwrap();
    assert_eq!(kept, "VERSION-2 edited\n", "恢复前现场必须被保全");
    println!("防丢验证：restore-before 版本保全了恢复前内容（{}）✅", kept.trim());

    // diff
    let d = v.diff_versions(hist2[0].id, v1.id).unwrap();
    println!("diff（最新 vs v1）：{:?}", d);

    // 统计
    let (snaps, blobs, bytes) = v.stats().unwrap();
    println!("快照库统计：{} 次快照 · {} blob · {} 字节", snaps, blobs, bytes);
    println!("E2E PASS —— 全链路验证通过");
}
