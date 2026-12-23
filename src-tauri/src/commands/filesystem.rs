use super::helpers::{fetch_item_tags, read_item_from_row};
use crate::db;
use crate::models::Item;
use base64::{engine::general_purpose, Engine as _};
use sqlx::SqlitePool;
use tauri::State;

// ── File system ───────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn open_file(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", "", &path])
            .spawn()
            .map_err(|e| format!("開啟檔案失敗: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("開啟檔案失敗: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("開啟檔案失敗: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_in_explorer(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // /select, 會打開檔案總管並選中該路徑
        std::process::Command::new("explorer")
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        let parent = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(path.clone());
        std::process::Command::new("xdg-open")
            .arg(&parent)
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    Ok(())
}

async fn import_or_refresh_item(path: &str, pool: &SqlitePool, confirmed: bool) -> Result<Item, String> {
    use std::time::UNIX_EPOCH;
    let p = std::path::Path::new(path);
    if !p.exists() {
        return Err(format!("路徑不存在：{}", path));
    }
    let is_dir = p.is_dir();
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let metadata = std::fs::metadata(p).map_err(|e| e.to_string())?;
    let mtime_unix = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let file_size: Option<i64> = if is_dir {
        None
    } else {
        Some(metadata.len() as i64)
    };
    let item_type = if is_dir { "folder" } else { "file" };
    let import_at = chrono::Local::now().to_rfc3339();

    let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM items WHERE REPLACE(path, '\\', '/') = ? COLLATE NOCASE")
        .bind(db::path_key(path)).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let id = if let Some(id) = existing {
        // Opening a file must not silently accept an external edit.
        id
    } else {
        if !confirmed && !is_dir && super::external::has_original(path, pool).await? {
            return Err("請先在檔案健檢確認移動或改名".into());
        }
        let inserted = db::insert_item(pool, path, item_type, &name, file_size, Some(mtime_unix), &import_at, None)
            .await.map_err(|e| e.to_string())?;
        if inserted != 0 { inserted } else {
            sqlx::query_scalar("SELECT id FROM items WHERE path = ?").bind(path)
                .fetch_one(pool).await.map_err(|e| e.to_string())?
        }
    };
    db::mark_item_seen(pool, id, &import_at).await.map_err(|e| e.to_string())?;
    let row = sqlx::query("SELECT * FROM items WHERE id = ?").bind(id)
        .fetch_one(pool).await.map_err(|e| e.to_string())?;
    let tags = fetch_item_tags(pool, id).await?;
    Ok(read_item_from_row(&row, tags))
}

#[tauri::command]
pub async fn quick_import_item(path: String, confirmed: Option<bool>, pool: State<'_, SqlitePool>) -> Result<Item, String> {
    let item = import_or_refresh_item(&path, &pool, confirmed.unwrap_or(false)).await?;
    sqlx::query("DELETE FROM untracked_paths WHERE path=?").bind(db::path_key(&path))
        .execute(&*pool).await.map_err(|e| e.to_string())?;
    Ok(item)
}

#[tauri::command]
pub async fn record_item_open(path: String, pool: State<'_, SqlitePool>) -> Result<(), String> {
    record_item_open_by_path(&path, &pool).await
}

async fn record_item_open_by_path(path: &str, pool: &SqlitePool) -> Result<(), String> {
    let item = import_or_refresh_item(path, pool, false).await?;
    db::increment_item_open_count(pool, item.id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_dir_files(path: String) -> Result<Vec<crate::models::FileItem>, String> {
    use std::path::Path;
    let dir = Path::new(&path);
    if !dir.is_dir() {
        return Err(format!("不是有效目錄：{}", path));
    }
    let mut dirs: Vec<crate::models::FileItem> = Vec::new();
    let mut files: Vec<crate::models::FileItem> = Vec::new();

    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let metadata = entry.metadata().map_err(|e| e.to_string())?;
        let p = entry.path();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_dir = metadata.is_dir();

        let extension = if is_dir {
            None
        } else {
            p.extension().map(|e| e.to_string_lossy().to_string())
        };
        let file_size = if is_dir { None } else { Some(metadata.len()) };
        let modified_time = metadata.modified().ok().map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        });

        let item = crate::models::FileItem {
            name,
            path: p.to_string_lossy().to_string(),
            is_dir,
            file_size,
            modified_time,
            modified_seconds: metadata.modified().ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64),
            extension,
        };
        if is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }

    dirs.sort_by_key(|a| a.name.to_lowercase());
    files.sort_by_key(|a| a.name.to_lowercase());
    dirs.extend(files);
    Ok(dirs)
}

#[tauri::command]
pub async fn list_subdirs(path: String) -> Result<Vec<String>, String> {
    let dir = std::path::Path::new(&path);
    if !dir.is_dir() {
        return Err(format!("不是有效目錄：{}", path));
    }
    let mut subdirs: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if entry.file_type().ok()?.is_dir() {
                Some(entry.path().to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect();
    subdirs.sort();
    Ok(subdirs)
}

#[tauri::command]
pub async fn get_image_base64_by_path(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpeg")
        .to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "image/jpeg",
    };
    Ok(format!(
        "data:{};base64,{}",
        mime,
        general_purpose::STANDARD.encode(&bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn refresh_reuses_normalized_path_and_preserves_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let pool = db::init_db(dir.path()).await.unwrap();
        let file = dir.path().join("Book.zip");
        std::fs::write(&file, b"fixture").unwrap();
        let original = file.to_string_lossy().replace('\\', "/");
        let id = db::insert_item(&pool, &original, "file", "Custom name", Some(7), None, "old", None).await.unwrap();
        sqlx::query("UPDATE items SET note='Keep',open_count=5 WHERE id=?").bind(id).execute(&pool).await.unwrap();
        let item = import_or_refresh_item(&file.to_string_lossy(), &pool, false).await.unwrap();
        assert_eq!(item.id, id);
        assert_eq!(item.name, "Custom name");
        assert_eq!(item.note.as_deref(), Some("Keep"));
        assert_eq!(item.open_count, 5);
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
    }
    use sqlx::Row;
    use tempfile::tempdir;

    #[tokio::test]
    async fn record_item_open_by_path_imports_and_counts_untracked_file() {
        let dir = tempdir().unwrap();
        let pool = db::init_db(dir.path()).await.unwrap();
        let file_path = dir.path().join("book.zip");
        std::fs::write(&file_path, b"zip bytes").unwrap();
        let path = file_path.to_string_lossy().to_string();

        record_item_open_by_path(&path, &pool).await.unwrap();
        record_item_open_by_path(&path, &pool).await.unwrap();

        let row =
            sqlx::query("SELECT name, item_type, file_size, open_count FROM items WHERE path = ?")
                .bind(&path)
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(row.get::<String, _>("name"), "book.zip");
        assert_eq!(row.get::<String, _>("item_type"), "file");
        assert_eq!(row.get::<i64, _>("file_size"), 9);
        assert_eq!(row.get::<i64, _>("open_count"), 2);
    }
}
