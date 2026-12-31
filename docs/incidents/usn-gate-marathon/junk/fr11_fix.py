# -*- coding: utf-8 -*-
"""修正 top_files：返回 (Row, volume_id)；删占位 r_vol"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

# 1) store: top_files 改签名与返回
p1 = r'D:\文件管理系统\core\crates\store\src\lib.rs'
s = io.open(p1, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

old = """    pub fn top_files(
        &self,
        volume_id: Option<i64>,
        limit: u32,
    ) -> rusqlite::Result<Vec<Row>> {"""
new = """    pub fn top_files(
        &self,
        volume_id: Option<i64>,
        limit: u32,
    ) -> rusqlite::Result<Vec<(Row, i64)>> {"""
assert n.count(old) == 1
n = n.replace(old, new, 1)

old2 = """        let mut out = Vec::new();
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
    }"""
new2 = """        let mut out = Vec::new();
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
    }"""
assert n.count(old2) == 1
n = n.replace(old2, new2, 1)

out = n.replace('\n', '\r\n') if crlf else n
io.open(p1, 'w', encoding='utf-8', newline='').write(out)
print('store fixed')

# 2) main.rs：删占位 r_vol，用元组 vid
p2 = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p2, encoding='utf-8', newline='').read()
crlf2 = '\r\n' in s
n = s.replace('\r\n', '\n')

old3 = """    let rows = st
        .top_files(vid, limit.unwrap_or(50))
        .map_err(|e| e.to_string())?;
    let vols = state.volumes.lock().unwrap();
    Ok(rows
        .into_iter()
        .map(|r| {
            let root = vols
                .iter()
                .find(|(v, _, _)| *v == r_vol(&vols, r))
                .map(|(_, root, _)| root.clone())
                .unwrap_or_default();
            StatsFileDto {
                frn: format!("{}:{}", r_vol(&vols, r), r.frn),
                path: None,
                name: r.name,
                size: r.size,
                mtime: r.mtime,
                root,
            }
        })
        .collect())
}

fn r_vol(_vols: &[(u8, String, i64)], _r: &store::Row) -> u8 {
    0 // 占位：top_files 返回的行需要携带 volume_id，见下一版
}"""
new3 = """    let rows = st
        .top_files(vid, limit.unwrap_or(50))
        .map_err(|e| e.to_string())?;
    let vols = state.volumes.lock().unwrap();
    Ok(rows
        .into_iter()
        .map(|(r, vid)| {
            let (vol, root) = vols
                .iter()
                .find(|(_, _, v)| *v == vid)
                .map(|(v, r, _)| (*v, r.clone()))
                .unwrap_or((0u8, String::new()));
            StatsFileDto {
                frn: format!("{}:{}", vol, r.frn),
                path: None,
                name: r.name,
                size: r.size,
                mtime: r.mtime,
                root,
            }
        })
        .collect())
}"""
assert n.count(old3) == 1
n = n.replace(old3, new3, 1)

out = n.replace('\n', '\r\n') if crlf2 else n
io.open(p2, 'w', encoding='utf-8', newline='').write(out)
print('main.rs fixed')
