use super::{external, helpers, rules};
use crate::{
    db,
    models::{Item, TagRuleInput},
    scanner,
};
use anyhow::{Context, Result};
use serde::Serialize;
use sqlx::{Row, SqlitePool};
use std::{collections::HashSet, fs, path::Path, time::UNIX_EPOCH};
use tauri::State;

#[derive(Serialize)]
pub struct Intake {
    imported: Vec<Item>,
    matches: Vec<external::ExternalMatch>,
}

#[tauri::command]
pub async fn intake_new_items(
    paths: Vec<String>,
    rules: Vec<TagRuleInput>,
    pool: State<'_, SqlitePool>,
) -> Result<Intake, String> {
    ingest(&pool, paths, &rules)
        .await
        .map_err(|e| e.to_string())
}

fn modified(meta: &fs::Metadata) -> Option<i64> {
    Some(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs() as i64,
    )
}

async fn ingest(pool: &SqlitePool, paths: Vec<String>, rules: &[TagRuleInput]) -> Result<Intake> {
    let mut entries = Vec::new();
    let mut files = Vec::new();
    for path in paths {
        let meta = fs::metadata(&path)?;
        if meta.is_file() {
            files.push(path.clone());
        } else if !meta.is_dir() {
            continue;
        }
        entries.push((path, meta));
    }
    let matches = external::find_matches(files, pool).await?;
    let candidates: HashSet<_> = matches.iter().map(|m| m.path.as_str()).collect();
    let now = chrono::Local::now().to_rfc3339();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let mut rows = Vec::new();
    for (path, meta) in entries {
        if candidates.contains(path.as_str()) {
            continue;
        }
        let key = db::path_key(&path);
        if sqlx::query_scalar::<_, i64>("SELECT 1 FROM untracked_paths WHERE path=?")
            .bind(&key)
            .fetch_optional(&mut *tx)
            .await?
            .is_some()
        {
            continue;
        }
        let current = fs::metadata(&path)?;
        anyhow::ensure!(
            meta.is_file() == current.is_file()
                && meta.len() == current.len()
                && meta.modified().ok() == current.modified().ok(),
            "檔案正在變更，請重新整理"
        );
        let name = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .context("無效檔名")?;
        let kind = if meta.is_file() { "file" } else { "folder" };
        let id = db::insert_item(
            &mut *tx,
            &path,
            kind,
            name,
            meta.is_file().then_some(meta.len() as i64),
            modified(&meta),
            &now,
            None,
        )
        .await?;
        if id != 0 && meta.is_file() && !rules.is_empty() {
            for tag in rules::collect_item_rule_tags(name, rules).map_err(anyhow::Error::msg)? {
                sqlx::query("INSERT OR IGNORE INTO tags(name) VALUES (?)")
                    .bind(&tag)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("INSERT OR IGNORE INTO item_tags(item_id,tag_id,source) SELECT ?,id,'rule' FROM tags WHERE name=?")
                    .bind(id).bind(&tag).execute(&mut *tx).await?;
            }
        }
        rows.push(
            sqlx::query("SELECT * FROM items WHERE path=?")
                .bind(path)
                .fetch_one(&mut *tx)
                .await?,
        );
    }
    tx.commit().await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.get("id")).collect();
    let mut tags = helpers::fetch_tags_for_items(pool, &ids)
        .await
        .map_err(anyhow::Error::msg)?;
    let imported = rows
        .iter()
        .zip(ids)
        .map(|(r, id)| helpers::read_item_from_row(r, tags.remove(&id).unwrap_or_default()))
        .collect();
    Ok(Intake { imported, matches })
}

// Backfill only unchanged local files. Never hydrate cloud placeholders just for indexing.
fn local_hash(path: &Path, size: i64, mtime: i64) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0
            || path.to_string_lossy().starts_with(r"\\")
        {
            return None;
        }
    }
    if !meta.is_file() || meta.len() as i64 != size || modified(&meta)? != mtime {
        return None;
    }
    scanner::compute_file_fingerprint(path)
}

#[tauri::command]
pub async fn index_local_fingerprints(
    ids: Vec<i64>,
    pool: State<'_, SqlitePool>,
) -> Result<(), String> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _permit = LIMIT.acquire().await.map_err(|e| e.to_string())?;
    for id in ids {
        let row:Option<(String,i64,i64)>=sqlx::query_as("SELECT path,file_size,file_modified_at FROM items WHERE id=? AND fingerprint IS NULL AND item_type='file' AND file_size IS NOT NULL AND file_modified_at IS NOT NULL")
            .bind(id).fetch_optional(&*pool).await.map_err(|e|e.to_string())?;
        let Some((path, size, time)) = row else {
            continue;
        };
        let src = path.clone();
        let hash =
            tauri::async_runtime::spawn_blocking(move || local_hash(Path::new(&src), size, time))
                .await
                .map_err(|e| e.to_string())?;
        if let Some(hash) = hash {
            sqlx::query("UPDATE items SET fingerprint=? WHERE id=? AND path=? AND file_size=? AND file_modified_at=? AND fingerprint IS NULL")
                .bind(hash).bind(id).bind(path).bind(size).bind(time).execute(&*pool).await.map_err(|e|e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn only_new_entries_are_inserted_and_renames_wait_for_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let pool = db::init_db(dir.path()).await.unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
        let old = path("old.zip");
        fs::write(&old, b"original").unwrap();
        let original = ingest(&pool, vec![old.clone()], &[])
            .await
            .unwrap()
            .imported
            .remove(0);
        let fp = local_hash(Path::new(&old), 8, original.file_modified_at.unwrap()).unwrap();
        db::update_item_fingerprint(&pool, original.id, &fp)
            .await
            .unwrap();
        let moved = path("renamed.zip");
        fs::rename(&old, &moved).unwrap();
        let new = path("new.zip");
        fs::write(&new, b"distinct").unwrap();
        let folder = path("new-folder");
        fs::create_dir(&folder).unwrap();
        let skipped = path("ignored.zip");
        fs::write(&skipped, b"skipped").unwrap();
        sqlx::query("INSERT INTO untracked_paths VALUES (?)")
            .bind(db::path_key(&skipped))
            .execute(&pool)
            .await
            .unwrap();
        let rules = vec![TagRuleInput {
            name: "test".into(),
            match_type: "prefix".into(),
            pattern: "new".into(),
            tag_name: "new tag".into(),
        }];
        let result = ingest(
            &pool,
            vec![new.clone(), folder, moved.clone(), skipped],
            &rules,
        )
        .await
        .unwrap();
        assert_eq!(result.imported.len(), 2);
        assert_eq!(result.imported[0].tags[0].name, "new tag");
        assert!(result.imported[1].tags.is_empty());
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].path, moved);
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT path FROM items WHERE id=?")
                .bind(original.id)
                .fetch_one(&pool)
                .await
                .unwrap(),
            old
        );
        fs::write(&new, b"modified more").unwrap();
        let again = ingest(&pool, vec![new], &[]).await.unwrap();
        assert_eq!(again.imported[0].file_size, Some(8));
        assert_eq!(again.imported[0].tags.len(), 1);
    }
}
