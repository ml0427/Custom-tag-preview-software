//! One-time opt-in cleanup. The WebView never supplies paths.
use crate::storage::{atomic_json, load_json, plain};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use tauri::Manager;

#[cfg(windows)]
mod recycle;

const MARKER: &str = "legacy-cleanup-v1.json";
// SHA-256 of the pre-1.0 desktop icon. Never remove custom shortcut artwork.
const LEGACY_ICON: &str = "612e232b56ee6e46b6b84a6ebf7ef79b3b903a8e0ee3a50b21a54c48efdf1bfc";

pub struct Cleanup {
    roaming: PathBuf,
    local: PathBuf,
    // Only act on the inventory shown by the main window in this process.
    offered: Mutex<Option<Vec<Item>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Thumbnail,
    Icon,
    Database,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    path: PathBuf,
    kind: Kind,
    size: u64,
    modified: SystemTime,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    database: usize,
    thumbnails: usize,
    icons: usize,
    bytes: u64,
    migration_detected: bool,
}

fn numbered(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

fn thumbnail(name: &str) -> bool {
    name.strip_suffix(".jpg")
        .or_else(|| name.strip_suffix(".version.json"))
        .is_some_and(|id| numbered(id) && !id.starts_with('0'))
}

fn old_icon(name: &str) -> bool {
    name.strip_prefix("ctp-0.")
        .and_then(|s| s.strip_suffix(".ico"))
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(minor, patch)| numbered(minor) && numbered(patch))
}

fn open_source(path: &Path) -> Result<File> {
    ensure!(plain(path, false)?, "舊資料已異動，請重新啟動");
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny writers and deletion while reading; don't follow reparse points.
        options.share_mode(1).custom_flags(0x00200000);
    }
    options
        .open(path)
        .with_context(|| format!("無法讀取 {}，請關閉舊版程式", path.display()))
}

impl Item {
    fn unchanged(&self) -> bool {
        let Some(parent) = self.path.parent() else {
            return false;
        };
        matches!(plain(parent, true), Ok(true))
            && matches!(plain(&self.path, false), Ok(true))
            && fs::symlink_metadata(&self.path)
                .is_ok_and(|m| m.len() == self.size && m.modified().ok() == Some(self.modified))
    }
}

impl Cleanup {
    pub fn new(roaming: PathBuf, local: PathBuf) -> Self {
        Self {
            roaming,
            local,
            offered: Mutex::default(),
        }
    }

    fn inventory(&self) -> Result<Vec<Item>> {
        let mut items = Vec::new();
        let mut add = |path: PathBuf, kind: Kind| -> Result<()> {
            if plain(&path, false)? {
                let m = fs::symlink_metadata(&path)?;
                if kind == Kind::Icon
                    && (m.len() != 23_647
                        || format!("{:x}", Sha256::digest(fs::read(&path)?)) != LEGACY_ICON)
                {
                    return Ok(());
                }
                items.push(Item {
                    path,
                    kind,
                    size: m.len(),
                    modified: m.modified()?,
                });
            }
            Ok(())
        };
        ensure!(plain(&self.roaming, true)?, "找不到程式資料目錄");
        let cache = self.roaming.join("thumb_cache");
        for (dir, kind, matches) in [
            (&cache, Kind::Thumbnail, thumbnail as fn(&str) -> bool),
            (&self.local, Kind::Icon, old_icon),
        ] {
            if !plain(dir, true)? {
                continue;
            }
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let name = entry.file_name();
                if name.to_str().is_some_and(matches) {
                    add(entry.path(), kind)?;
                }
            }
        }
        add(self.roaming.join("comic.db"), Kind::Database)?;
        items.sort_by(|a, b| (a.kind, &a.path).cmp(&(b.kind, &b.path)));
        Ok(items)
    }

    fn migrated(&self) -> bool {
        load_json::<BTreeMap<String, String>>(&self.roaming.join("legacy-tags.json"))
            .ok()
            .flatten()
            .is_some_and(|map| !map.is_empty())
    }

    fn status(&self) -> Result<Option<Summary>> {
        let mut offered = self
            .offered
            .lock()
            .map_err(|_| anyhow::anyhow!("無法讀取清理狀態"))?;
        if plain(&self.roaming.join(MARKER), false)? {
            return Ok(None);
        }
        let items = self.inventory()?;
        if items.is_empty() {
            return Ok(None);
        }
        let mut summary = Summary {
            database: 0,
            thumbnails: 0,
            icons: 0,
            bytes: 0,
            migration_detected: self.migrated(),
        };
        for item in &items {
            match item.kind {
                Kind::Database => summary.database += 1,
                Kind::Icon => summary.icons += 1,
                Kind::Thumbnail => summary.thumbnails += 1,
            }
            summary.bytes += item.size;
        }
        *offered = Some(items);
        Ok(Some(summary))
    }

    fn check_database(&self) -> Result<Option<File>> {
        let path = self.roaming.join("comic.db");
        if !plain(&path, false)? {
            return Ok(None);
        }
        let mut db = open_source(&path)?;
        let mut header = [0; 16];
        db.read_exact(&mut header)?;
        ensure!(
            &header == b"SQLite format 3\0",
            "無法辨識舊資料庫，已保留原檔"
        );
        for suffix in ["-wal", "-shm", "-journal"] {
            ensure!(
                !plain(&self.roaming.join(format!("comic.db{suffix}")), false)?,
                "發現 SQLite 交易檔，請先用舊版確認資料完整並正常關閉。已保留舊資料庫"
            );
        }
        Ok(Some(db))
    }

    fn decide(&self, cleanup: bool) -> Result<()> {
        #[cfg(windows)]
        return self.decide_with(cleanup, recycle::move_items);
        #[cfg(not(windows))]
        self.decide_with(cleanup, |_| anyhow::bail!("舊資料清理只支援 Windows"))
    }

    fn decide_with(&self, cleanup: bool, recycle: impl Fn(&[Item]) -> Result<()>) -> Result<()> {
        let mut offered = self
            .offered
            .lock()
            .map_err(|_| anyhow::anyhow!("無法讀取清理狀態"))?;
        let items = offered.as_mut().context("請先確認舊資料清單")?;
        let marker = self.roaming.join(MARKER);
        ensure!(
            plain(&self.roaming, true)? && !plain(&marker, false)?,
            "舊資料已處理"
        );
        if cleanup {
            ensure!(
                self.inventory()? == *items && !items.is_empty(),
                "舊資料已變動，請重新啟動後再試"
            );
            // Hold the database read lock until every less critical file has moved.
            let db = self.check_database()?;
            let move_batch = |batch: &[Item]| -> Result<()> {
                if batch.is_empty() {
                    return Ok(());
                }
                ensure!(
                    batch.iter().all(Item::unchanged),
                    "舊資料已變動，請重新啟動後再試"
                );
                recycle(batch)?;
                for item in batch {
                    ensure!(
                        !item.path.try_exists()?,
                        "未移至資源回收筒 {}",
                        item.path.display()
                    );
                }
                Ok(())
            };
            let result = (|| -> Result<()> {
                let (cache, database) =
                    items.split_at(items.partition_point(|i| i.kind != Kind::Database));
                move_batch(cache)?;
                if !database.is_empty() {
                    ensure!(
                        db.is_some() && self.check_database()?.is_some(),
                        "舊資料庫已變動"
                    );
                    drop(db);
                    move_batch(database)?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                // Retry only the original items still present, never newly discovered files.
                items.retain(|i| i.path.try_exists().unwrap_or(true));
                return Err(error).context("清理未完成。已移動的檔案可從資源回收筒還原");
            }
        }
        atomic_json(&marker, &serde_json::json!({"cleanup":cleanup})).context(if cleanup {
            "已移至資源回收筒，但無法儲存紀錄"
        } else {
            "已保留舊資料，但無法儲存選擇"
        })?;
        *offered = None;
        Ok(())
    }
}

#[tauri::command]
pub async fn legacy_cleanup_status(
    window: tauri::WebviewWindow,
) -> Result<Option<Summary>, String> {
    if window.label() != "main" {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || window.state::<Cleanup>().status())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn legacy_cleanup_decide(
    window: tauri::WebviewWindow,
    cleanup: bool,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("請從主視窗處理舊資料".into());
    }
    tauri::async_runtime::spawn_blocking(move || window.state::<Cleanup>().decide(cleanup))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests;
