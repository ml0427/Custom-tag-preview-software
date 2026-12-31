use crate::{storage::Store, thumbnail_cache, zip_utils};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose, Engine as _};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;

fn image_data_url(data: &[u8]) -> String {
    format!(
        "data:{};base64,{}",
        zip_utils::image_content_type(data),
        general_purpose::STANDARD.encode(data)
    )
}

fn matches_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|ext| e.eq_ignore_ascii_case(ext)))
}

fn is_archive(path: &Path) -> bool {
    matches_extension(path, &["zip", "cbz"])
}

fn is_image(path: &Path) -> bool {
    matches_extension(path, &["jpg", "jpeg", "png", "gif", "webp", "bmp"])
}

#[tauri::command]
pub async fn readable_path(path: String) -> Result<bool, String> {
    blocking(move || {
        let p = Path::new(&path);
        if !p.is_dir() {
            return Ok(p.is_file() && is_archive(p));
        }
        for entry in fs::read_dir(p)? {
            let Ok(entry) = entry else { continue };
            if is_image(&entry.path()) && entry.file_type().is_ok_and(|t| t.is_file()) {
                return Ok(true);
            }
        }
        Ok(false)
    })
    .await
}

fn path_for(store: &Store, id: i64) -> Result<PathBuf> {
    store.lock()?.path(id)
}

fn cover_for(store: &Store, id: i64) -> Result<(PathBuf, Option<String>)> {
    let library = store.lock()?;
    let path = library.path(id)?;
    let cover = library
        .rows
        .get(&crate::storage::key(&path))
        .and_then(|row| row.entry.cover.clone());
    Ok((path, cover))
}

fn archive_path(path: &Path) -> Result<&str> {
    ensure!(is_archive(path), "僅支援 ZIP 或 CBZ 壓縮檔");
    path.to_str().context("無效的檔案路徑")
}

fn read_cover(path: &Path, cover: Option<&str>) -> Result<Vec<u8>> {
    if is_image(path) {
        return Ok(fs::read(path)?);
    }
    let archive = archive_path(path)?;
    if let Some(cover) = cover {
        return zip_utils::extract_image(archive, cover);
    }
    let entries = zip_utils::get_image_entries(archive)?;
    zip_utils::extract_image(archive, entries.first().context("壓縮檔內沒有圖片")?)
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_image_base64_by_path(path: String) -> Result<String, String> {
    blocking(move || {
        ensure!(is_image(Path::new(&path)), "不支援的圖片格式");
        Ok(image_data_url(&fs::read(path)?))
    })
    .await
}

#[tauri::command]
pub async fn get_item_images(id: i64, store: State<'_, Store>) -> Result<Vec<String>, String> {
    let path = path_for(&store, id).map_err(|e| e.to_string())?;
    get_archive_images_by_path(path.to_string_lossy().into_owned()).await
}

#[tauri::command]
pub async fn get_item_image_base64(
    id: i64,
    image_path: String,
    store: State<'_, Store>,
) -> Result<String, String> {
    let path = path_for(&store, id).map_err(|e| e.to_string())?;
    get_archive_image_base64_by_path(path.to_string_lossy().into_owned(), image_path).await
}

#[tauri::command]
pub async fn get_archive_images_by_path(path: String) -> Result<Vec<String>, String> {
    if !is_archive(Path::new(&path)) {
        return Ok(Vec::new());
    }
    blocking(move || zip_utils::get_image_entries(&path)).await
}

#[tauri::command]
pub async fn get_archive_image_base64_by_path(
    path: String,
    image_path: String,
) -> Result<String, String> {
    blocking(move || {
        let archive = archive_path(Path::new(&path))?;
        Ok(image_data_url(&zip_utils::extract_image(
            archive,
            &image_path,
        )?))
    })
    .await
}

#[tauri::command]
pub async fn set_item_cover(
    id: i64,
    image_path: String,
    store: State<'_, Store>,
) -> Result<(), String> {
    let path = path_for(&store, id).map_err(|e| e.to_string())?;
    let (path, image_path) = blocking(move || {
        let entries = zip_utils::get_image_entries(archive_path(&path)?)?;
        ensure!(entries.contains(&image_path), "找不到指定的封面");
        Ok((path, image_path))
    })
    .await?;
    let mut library = store.lock().map_err(|e| e.to_string())?;
    if library.path(id).map_err(|e| e.to_string())? != path {
        return Err("檔案位置已變更，請重新選取封面".into());
    }
    // Cache validation includes the selected entry. Rebuild only on demand.
    library
        .edit(&path, |entry| entry.cover = Some(image_path))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_cover_base64(id: i64, store: State<'_, Store>) -> Result<String, String> {
    let (path, cover) = cover_for(&store, id).map_err(|e| e.to_string())?;
    if !is_archive(&path) && !is_image(&path) {
        return Ok(String::new());
    }
    blocking(move || Ok(image_data_url(&read_cover(&path, cover.as_deref())?))).await
}

#[tauri::command]
pub async fn get_zip_cover_by_path(path: String) -> Result<String, String> {
    blocking(move || {
        let path = Path::new(&path);
        archive_path(path)?;
        Ok(image_data_url(&read_cover(path, None)?))
    })
    .await
}

/// Only the exact token returned by ensure_thumb_cache can be used as a URI.
pub fn cached_image(token: &str) -> Option<Vec<u8>> {
    thumbnail_cache::serve(token)
}

#[tauri::command]
pub async fn ensure_thumb_cache(id: i64, store: State<'_, Store>) -> Result<String, String> {
    let (path, cover) = cover_for(&store, id).map_err(|e| e.to_string())?;
    let policy = store.lock().map_err(|e| e.to_string())?.policy.clone();
    if !path.parent().is_some_and(|dir| policy.managed(dir)) {
        return crate::shell::native_image(path.to_string_lossy().into_owned(), 256, false).await;
    }
    blocking(move || {
        ensure!(is_archive(&path) || is_image(&path), "無法產生縮圖");
        match thumbnail_cache::get_or_create_with_policy(&policy, &path, cover.as_deref(), || {
            read_cover(&path, cover.as_deref())
        })? {
            thumbnail_cache::Thumbnail::Token(token) => Ok(token),
            thumbnail_cache::Thumbnail::Inline(data) => Ok(image_data_url(&data)),
        }
    })
    .await
}
