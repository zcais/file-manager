import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
# index_status 附近插命令
i = s.find('fn index_status')
line_start = s.rfind('\n', 0, i) + 1
# 找 index_status 的 fn 上一行（#[tauri::command]）
cmd_start = s.rfind('#[tauri::command]', 0, i)

insert = '''#[tauri::command]
fn stats_top_files(
    state: State<'_, AppState>,
    volume: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<StatsFileDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    let vid = match &volume {
        Some(v) => {
            let vols = state.volumes.lock().unwrap();
            vols.iter().find(|(_, root, _)| root == v).map(|(_, _, vid)| *vid)
        }
        None => None,
    };
    let rows = st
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
}

#[derive(Serialize)]
struct StatsFileDto {
    frn: String,
    path: Option<String>,
    name: String,
    size: u64,
    mtime: u64,
    root: String,
}

#[derive(Serialize)]
struct VolumeStatDto {
    vol: u8,
    root: String,
    total_size: u64,
    files: i64,
    dirs: i64,
}

#[tauri::command]
fn stats_volumes(state: State<'_, AppState>) -> Result<Vec<VolumeStatDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    let stats = st.volume_stats().map_err(|e| e.to_string())?;
    let vols = state.volumes.lock().unwrap();
    Ok(stats
        .into_iter()
        .map(|(vid, total, files, dirs)| {
            let (vol, root) = vols
                .iter()
                .find(|(_, _, v)| *v == vid)
                .map(|(v, r, _)| (*v, r.clone()))
                .unwrap_or((0, String::new()));
            VolumeStatDto { vol, root, total_size: total, files, dirs }
        })
        .collect())
}

#[derive(Serialize)]
struct ExtStatDto {
    ext: String,
    total_size: u64,
    count: i64,
}

#[tauri::command]
fn stats_exts(state: State<'_, AppState>, limit: Option<u32>) -> Result<Vec<ExtStatDto>, String> {
    let guard = state.store.lock().unwrap();
    let st = guard.as_ref().ok_or("索引库未就绪")?;
    Ok(st
        .ext_stats(limit.unwrap_or(20))
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(ext, total, cnt)| ExtStatDto { ext, total_size: total, count: cnt })
        .collect())
}

'''
n2 = s[:cmd_start] + insert + s[cmd_start:]
s2 = n2.replace('\n', '\r\n') if '\r\n' in s else n2
io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', 'w', encoding='utf-8', newline='').write(s2)
print('commands inserted')
