//! FR-12 标签与快速访问：独立持久化（tags.json），索引重建零影响
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TagStore {
    /// frn 复合键（"0:12345"）→ 标签名列表
    tags: BTreeMap<String, Vec<String>>,
    /// 快速访问：路径列表（有序）
    favorites: Vec<String>,
}

pub struct TagDb(pub Mutex<TagStore>);

impl TagDb {
    pub fn static_save(db: &TagDb, dir: &std::path::Path) -> Result<(), String> { db.save(dir) }

    pub fn load(dir: &std::path::Path) -> Self {
        let path = dir.join("tags.json");
        let inner = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<TagStore>(&b).ok())
            .unwrap_or_default();
        TagDb(Mutex::new(inner))
    }

    fn save(&self, dir: &std::path::Path) -> Result<(), String> {
        let guard = self.0.lock().map_err(|e| e.to_string())?;
        let json = serde_json::to_vec_pretty(&*guard).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("tags.json"), json).map_err(|e| e.to_string())
    }

    pub fn set_tags(&self, dir: &std::path::Path, frn: String, mut tags: Vec<String>) -> Result<(), String> {
        tags.sort();
        tags.dedup();
        {
            let mut g = self.0.lock().map_err(|e| e.to_string())?;
            if tags.is_empty() { g.tags.remove(&frn); } else { g.tags.insert(frn, tags); }
        }
        self.save(dir)
    }

    pub fn all(&self) -> TagStore { self.0.lock().map(|g| g.clone()).unwrap_or_default() }
}

#[derive(Serialize)]
pub struct TaggedItem {
    pub frn: String,
    pub tags: Vec<String>,
}

pub fn data_dir(_app: &tauri::AppHandle) -> PathBuf {
    dirs::data_local_dir().unwrap_or_default()
}

#[tauri::command]
pub fn tags_set(app: tauri::AppHandle, state: tauri::State<'_, crate::AppState>, frn: String, tags: Vec<String>) -> Result<(), String> {
    state.tagdb.set_tags(&data_dir(&app), frn, tags)
}

#[tauri::command]
pub fn tags_get(state: tauri::State<'_, crate::AppState>, frn: String) -> Vec<String> {
    state.tagdb.0.lock().ok().and_then(|g| g.tags.get(&frn).cloned()).unwrap_or_default()
}

#[tauri::command]
pub fn tags_all(state: tauri::State<'_, crate::AppState>) -> Vec<TaggedItem> {
    state.tagdb.all().tags.into_iter().map(|(frn, tags)| TaggedItem { frn, tags }).collect()
}

#[tauri::command]
pub fn favorites_set(app: tauri::AppHandle, state: tauri::State<'_, crate::AppState>, mut paths: Vec<String>) -> Result<(), String> {
    paths.retain(|p| !p.trim().is_empty());
    paths.dedup();
    {
        let mut g = state.tagdb.0.lock().map_err(|e| e.to_string())?;
        g.favorites = paths;
    }
    TagDb::static_save(&state.tagdb, &data_dir(&app))
}

#[tauri::command]
pub fn favorites_get(state: tauri::State<'_, crate::AppState>) -> Vec<String> {
    state.tagdb.0.lock().ok().map(|g| g.favorites.clone()).unwrap_or_default()
}
