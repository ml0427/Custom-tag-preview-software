use crate::{db, scanner, thumbnail_cache};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};
use std::{collections::HashMap, fs, path::Path, time::UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
pub struct Original {
    id: i64,
    path: String,
    verified: bool,
}

#[derive(Serialize)]
pub struct ExternalMatch {
    pub(super) path: String,
    originals: Vec<Original>,
}

pub(super) async fn has_original(path: &str, pool: &SqlitePool) -> Result<bool, String> {
    find_matches(vec![path.to_owned()], pool)
        .await
        .map(|hits| !hits.is_empty())
        .map_err(|e| e.to_string())
}

fn stamp(path: &str) -> Result<(i64, std::time::SystemTime)> {
    let meta = fs::metadata(path)?;
    ensure!(meta.is_file(), "不是一般檔案：{path}");
    Ok((meta.len() as i64, meta.modified()?))
}

fn fingerprint(path: &str) -> Result<String> {
    scanner::compute_file_fingerprint(Path::new(path))
        .with_context(|| format!("檔案無法讀取或仍在寫入，請稍後重試：{path}"))
}

// Bound the SQL parameters and avoid probing unrelated paths or hashing
// entire libraries. A candidate must be absent; a copy isn't a move.
pub(super) async fn find_matches(
    paths: Vec<String>,
    pool: &SqlitePool,
) -> Result<Vec<ExternalMatch>> {
    let by_size = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let mut sizes = HashMap::<i64, Vec<String>>::new();
        for path in paths {
            sizes.entry(stamp(&path)?.0).or_default().push(path);
        }
        Ok(sizes)
    })
    .await??;

    let mut rows = Vec::new();
    for sizes in by_size.keys().copied().collect::<Vec<_>>().chunks(400) {
        let mut q = QueryBuilder::<Sqlite>::new(
            "SELECT id, path, file_size, fingerprint FROM items WHERE item_type='file' AND file_size IN (",
        );
        let mut list = q.separated(", ");
        for size in sizes {
            list.push_bind(*size);
        }
        q.push(") ORDER BY id");
        rows.extend(
            q.build_query_as::<(i64, String, i64, Option<String>)>()
                .fetch_all(pool)
                .await?,
        );
    }

    tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let mut missing = HashMap::<_, Vec<_>>::new();
        for (id, path, size, fp) in rows {
            if !Path::new(&path).try_exists()? {
                missing.entry(size).or_default().push((id, path, fp));
            }
        }
        let mut matches = Vec::new();
        for (size, paths) in by_size {
            let Some(options) = missing.get(&size) else {
                continue;
            };
            for path in paths {
                let mut originals = Vec::new();
                let mut hash = None;
                for (id, old_path, old_fp) in options {
                    if let Some(expected) = old_fp {
                        if hash.is_none() {
                            hash = Some(fingerprint(&path)?);
                        }
                        if hash.as_ref() != Some(expected) {
                            continue;
                        }
                    }
                    originals.push(Original {
                        id: *id,
                        path: old_path.clone(),
                        verified: old_fp.is_some(),
                    });
                }
                if !originals.is_empty() {
                    matches.push(ExternalMatch { path, originals });
                }
            }
        }
        Ok(matches)
    })
    .await?
}

#[tauri::command]
pub async fn confirm_external_move(
    id: i64,
    path: String,
    pool: State<'_, SqlitePool>,
    app: AppHandle,
) -> Result<(), String> {
    accept(
        &pool,
        Some(id),
        path,
        &app.path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("thumb_cache"),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn accept_external_modification(
    path: String,
    pool: State<'_, SqlitePool>,
    app: AppHandle,
) -> Result<(), String> {
    accept(
        &pool,
        None,
        path,
        &app.path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("thumb_cache"),
    )
    .await
    .map_err(|e| e.to_string())
}

// Both operations keep the original item id. Recheck the filesystem after
// the dialog, and guard the single write against competing scans/imports.
async fn accept(pool: &SqlitePool, move_id: Option<i64>, path: String, cache: &Path) -> Result<()> {
    let (id, old_path, old_size, old_fp, old_time): (
        i64,
        String,
        Option<i64>,
        Option<String>,
        Option<i64>,
    ) = sqlx::query_as(
        "SELECT id,path,file_size,fingerprint,file_modified_at FROM items WHERE item_type='file'
             AND (id=? OR (? IS NULL AND REPLACE(path, '\\', '/')=? COLLATE NOCASE))",
    )
    .bind(move_id)
    .bind(move_id)
    .bind(db::path_key(&path))
    .fetch_optional(pool)
    .await?
    .context("找不到原檔案紀錄，請重新檢查")?;

    let target = path.clone();
    let (size, time, hash) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let (size, modified) = stamp(&target)?;
        let hash = fingerprint(&target)?;
        ensure!(
            stamp(&target)? == (size, modified),
            "檔案正在變更，請稍後重試"
        );
        Ok((
            size,
            modified.duration_since(UNIX_EPOCH)?.as_secs() as i64,
            hash,
        ))
    })
    .await??;
    if move_id.is_some() {
        ensure!(
            !Path::new(&old_path).try_exists()?,
            "原檔案仍存在，請重新檢查"
        );
        ensure!(old_size == Some(size), "檔案大小不符，請重新檢查");
        if let Some(expected) = &old_fp {
            ensure!(expected == &hash, "檔案內容不符，請重新檢查");
        }
    }
    let name = Path::new(&path)
        .file_name()
        .and_then(|v| v.to_str())
        .context("檔名無效")?;
    let updated = sqlx::query(
        "UPDATE items SET path=COALESCE(?,path), name=COALESCE(?,name), file_size=?, file_modified_at=?, fingerprint=?,
         exists_on_disk=1, missing_since=NULL, last_seen_at=?
         WHERE id=? AND path=? AND file_size IS ? AND fingerprint IS ? AND file_modified_at IS ?
         AND NOT EXISTS (SELECT 1 FROM items WHERE id<>? AND REPLACE(path, '\\', '/')=? COLLATE NOCASE)")
        .bind(move_id.map(|_| &path)).bind(move_id.map(|_| name)).bind(size).bind(time).bind(hash).bind(chrono::Local::now().to_rfc3339())
        .bind(id).bind(&old_path).bind(old_size).bind(old_fp).bind(old_time)
        .bind(id).bind(db::path_key(&path))
        .execute(pool).await?;
    ensure!(
        updated.rows_affected() == 1,
        "紀錄已更新或目標已被追蹤，請重新檢查"
    );

    let thumb = thumbnail_cache::cache_path(cache, id);
    let _ = fs::remove_file(thumb.with_extension("version.json"));
    let _ = fs::remove_file(thumb);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    async fn track(pool: &SqlitePool, path: &str, fp: Option<&str>) -> i64 {
        db::insert_item(pool, path, "file", "original", Some(3), Some(1), "now", fp)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn distinguish_copies_moves_and_unverified_candidates() -> Result<()> {
        let dir = tempdir()?;
        let pool = db::init_db(dir.path()).await?;
        let original = dir.path().join("old.zip");
        let new = dir.path().join("new.zip").to_string_lossy().into_owned();
        fs::write(&original, b"abc")?;
        fs::write(&new, b"abc")?;
        let hash = fingerprint(&new)?;
        let id = track(&pool, original.to_str().unwrap(), Some(&hash)).await;
        assert!(find_matches(vec![new.clone()], &pool).await?.is_empty());
        fs::remove_file(&original)?;
        fs::write(&new, b"xyz")?;
        assert!(find_matches(vec![new.clone()], &pool).await?.is_empty());
        assert!(accept(&pool, Some(id), new.clone(), dir.path())
            .await
            .is_err());
        fs::write(&new, b"abc")?;
        let legacy = track(&pool, dir.path().join("legacy.zip").to_str().unwrap(), None).await;
        let hits = find_matches(vec![new.clone()], &pool).await?;
        assert_eq!(hits.len(), 1);
        let options = &hits[0].originals;
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].id, id);
        assert!(options[0].verified);
        assert_eq!(options[1].id, legacy);
        assert!(!options[1].verified);
        fs::write(&original, b"abc")?;
        assert!(accept(&pool, Some(id), new.clone(), dir.path())
            .await
            .is_err());
        fs::remove_file(&original)?;
        track(&pool, &new, None).await;
        assert!(accept(&pool, Some(id), new, dir.path()).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn confirmed_move_and_modification_keep_tags_notes_and_counts() -> Result<()> {
        let dir = tempdir()?;
        let pool = db::init_db(dir.path()).await?;
        let old = dir.path().join("original.zip");
        let folder = dir.path().join("moved");
        fs::create_dir(&folder)?;
        let new = folder.join("renamed.zip").to_string_lossy().into_owned();
        fs::write(&new, b"abc")?;
        let hash = fingerprint(&new)?;
        let id = track(&pool, old.to_str().unwrap(), Some(&hash)).await;
        let tag = db::create_tag(&pool, "keep").await?;
        db::add_tag_to_item(&pool, id, tag.id).await?;
        db::update_item_note(&pool, id, "note").await?;
        db::increment_item_open_count(&pool, id).await?;
        db::mark_item_missing(&pool, id, "now").await?;
        accept(&pool, Some(id), new.clone(), dir.path()).await?;
        let thumb = thumbnail_cache::cache_path(dir.path(), id);
        fs::write(&thumb, b"outdated")?;
        fs::write(&new, b"changed")?;
        accept(&pool, None, new.clone(), dir.path()).await?;
        assert!(!thumb.exists());
        let row: (String, String, i64, String, i64, i64, String, i64) = sqlx::query_as(
            "SELECT path,name,file_size,note,open_count,exists_on_disk,fingerprint,tag_id
             FROM items JOIN item_tags ON items.id=item_tags.item_id WHERE items.id=? AND missing_since IS NULL")
            .bind(id).fetch_one(&pool).await?;
        assert_eq!(
            row,
            (
                new.clone(),
                "renamed.zip".into(),
                7,
                "note".into(),
                1,
                1,
                fingerprint(&new)?,
                tag.id
            )
        );
        Ok(())
    }
}
