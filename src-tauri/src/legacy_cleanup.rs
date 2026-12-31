//! One-time opt-in cleanup. The WebView never supplies paths.
use crate::storage::{atomic_json, load_json, plain};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use tauri::Manager;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MARKER: &str = "legacy-cleanup-v1.json";
// SHA-256 of the pre-1.0 desktop icon. Never remove custom shortcut artwork.
const LEGACY_ICON: &str = "612e232b56ee6e46b6b84a6ebf7ef79b3b903a8e0ee3a50b21a54c48efdf1bfc";

pub struct Cleanup {
    roaming: PathBuf,
    local: PathBuf,
    // Only act on the inventory shown by the main window in this process.
    offered: Mutex<Option<Vec<Item>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    path: PathBuf,
    member: String,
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
    backup_dir: PathBuf,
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

fn digest(mut reader: impl Read) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    io::copy(&mut reader, &mut hash)?;
    Ok(hash.finalize().into())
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
        let mut add = |path: PathBuf, member: String| -> Result<()> {
            if plain(&path, false)? {
                let m = fs::symlink_metadata(&path)?;
                if member.starts_with("Local/")
                    && (m.len() != 23_647
                        || format!("{:x}", Sha256::digest(fs::read(&path)?)) != LEGACY_ICON)
                {
                    return Ok(());
                }
                items.push(Item {
                    path,
                    member,
                    size: m.len(),
                    modified: m.modified()?,
                });
            }
            Ok(())
        };
        ensure!(plain(&self.roaming, true)?, "找不到程式資料目錄");
        let cache = self.roaming.join("thumb_cache");
        for (dir, prefix, matches) in [
            (&cache, "Roaming/thumb_cache", thumbnail as fn(&str) -> bool),
            (&self.local, "Local", old_icon),
        ] {
            if !plain(dir, true)? {
                continue;
            }
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let name = entry.file_name();
                if let Some(name) = name.to_str().filter(|s| matches(s)) {
                    add(entry.path(), format!("{prefix}/{name}"))?;
                }
            }
        }
        add(self.roaming.join("comic.db"), "Roaming/comic.db".into())?;
        // Delete the database last, after any locked cache/shortcut files.
        items.sort_by(|a, b| {
            (a.member == "Roaming/comic.db", &a.member)
                .cmp(&(b.member == "Roaming/comic.db", &b.member))
        });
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
            backup_dir: self.roaming.join("backups"),
            migration_detected: self.migrated(),
        };
        for item in &items {
            match item.member.as_str() {
                "Roaming/comic.db" => summary.database += 1,
                name if name.starts_with("Local/") => summary.icons += 1,
                _ => summary.thumbnails += 1,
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
                "發現 SQLite 交易檔，請先用舊版確認資料完整並正常關閉。已保留所有檔案"
            );
        }
        Ok(Some(db))
    }

    fn backup(&self, items: &[Item]) -> Result<PathBuf> {
        let dir = self.roaming.join("backups");
        if !plain(&dir, true)? {
            fs::create_dir(&dir)?;
        }
        let mut tmp = tempfile::Builder::new()
            .prefix("legacy-")
            .tempfile_in(&dir)?;
        let mut zip = ZipWriter::new(tmp.as_file_mut());
        for item in items {
            let method = if item.member.ends_with(".jpg") {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .large_file(item.size >= u32::MAX as u64);
            zip.start_file(&item.member, options)?;
            let size = io::copy(&mut open_source(&item.path)?, &mut zip)?;
            ensure!(size == item.size, "備份時舊資料已變動，請重新啟動");
        }
        zip.finish()?.sync_all()?;
        let path = dir.join(format!(
            "legacy-{}.zip",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
        ));
        tmp.persist_noclobber(&path).map_err(|e| e.error)?;
        Ok(path)
    }

    fn verify_and_clear(&self, items: &[Item], archive: &Path, db: Option<File>) -> Result<()> {
        let mut zip = ZipArchive::new(open_source(archive)?)?;
        ensure!(zip.len() == items.len(), "備份項目數不一致");
        let mut hashes = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let entry = zip.by_index(index)?;
            ensure!(
                entry.name() == item.member && entry.size() == item.size,
                "備份內容不一致"
            );
            let hash = digest(entry)?;
            ensure!(hash == digest(open_source(&item.path)?)?, "備份驗證失敗");
            hashes.push(hash);
        }
        ensure!(self.inventory()? == items, "舊資料已變動，請重新啟動");
        let mut db = db;
        for (item, hash) in items.iter().zip(hashes) {
            let parent = item.path.parent().context("無效的舊資料路徑")?;
            ensure!(
                plain(parent, true)? && digest(open_source(&item.path)?)? == hash,
                "原檔已變動，已停止清理"
            );
            if item.member == "Roaming/comic.db" {
                self.check_database()?;
                drop(db.take());
            }
            fs::remove_file(&item.path)
                .with_context(|| format!("無法移除 {}", item.path.display()))?;
        }
        // Never recursively delete a cache directory. Unknown files are retained.
        if items
            .iter()
            .any(|i| i.member.starts_with("Roaming/thumb_cache/"))
        {
            let _ = fs::remove_dir(self.roaming.join("thumb_cache"));
        }
        Ok(())
    }

    fn decide(&self, cleanup: bool) -> Result<Option<PathBuf>> {
        let mut offered = self
            .offered
            .lock()
            .map_err(|_| anyhow::anyhow!("無法讀取清理狀態"))?;
        let items = offered.as_ref().context("請先確認舊資料清單")?;
        let marker = self.roaming.join(MARKER);
        ensure!(
            plain(&self.roaming, true)? && !plain(&marker, false)?,
            "舊資料已處理"
        );
        let result = if cleanup {
            ensure!(
                self.inventory()? == *items,
                "舊資料已變動，請重新啟動後再試"
            );
            let db = self.check_database()?;
            let archive = self.backup(items).context("無法建立備份，原檔已保留")?;
            self.verify_and_clear(items, &archive, db)
                .with_context(|| format!("清理未完成，備份位置 {}", archive.display()))?;
            Some(archive)
        } else {
            None
        };
        atomic_json(
            &marker,
            &serde_json::json!({"cleanup":cleanup,"backup":result}),
        )
        .with_context(|| match &result {
            Some(path) => format!("已清理，但無法儲存紀錄。備份位置 {}", path.display()),
            None => "已保留舊資料，但無法儲存選擇".to_owned(),
        })?;
        *offered = None;
        Ok(result)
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
) -> Result<Option<PathBuf>, String> {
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
