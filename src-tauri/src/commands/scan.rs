use crate::storage::*;
use anyhow::{ensure, Result};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
use tauri::{Emitter, Manager, State};
use walkdir::WalkDir;

#[derive(Clone, Default, Serialize)]
pub struct Progress {
    pub folders: usize,
    pub items: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}
#[tauri::command]
pub fn index_status(store: State<'_, Store>) -> Result<String, String> {
    store
        .lock()
        .map(|l| l.status.to_string())
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn cancel_scan(store: State<'_, Store>) {
    store.cancel.store(true, Ordering::Release);
}

#[cfg(windows)]
fn junction(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & 0x400 != 0)
}
#[cfg(not(windows))]
fn junction(_: &Path) -> bool {
    false
}

pub(super) fn rebuild(
    store: &Store,
    paths: Vec<String>,
    full: bool,
    report: impl Fn(&Progress),
) -> Result<Progress> {
    let roots: BTreeSet<_> = paths.iter().map(PathBuf::from).collect();
    ensure!(
        !roots.is_empty()
            && roots.iter().all(|p| p.is_absolute()
                && !p
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(".ctp"))),
        "請指定有效的資料夾"
    );
    {
        let mut l = store.settled()?;
        ensure!(!l.scanning, "索引重建中");
        store.cancel.store(false, Ordering::Release);
        l.scanning = true;
        l.touched.clear();
        l.edited_dirs.clear();
    }
    let mut status = Progress::default();
    let mut rows = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut failed = BTreeSet::new();
    let mut unscanned = BTreeSet::new();
    let mut last = std::time::Instant::now();
    for root in roots.iter().filter(|p| {
        !roots
            .iter()
            .any(|other| other != *p && p.starts_with(other))
    }) {
        if !root.is_dir() {
            failed.insert(key(root));
            status.errors.push(format!("無法存取 {}", root.display()));
            continue;
        }
        // Do not enter .ctp, archive files or junctions. No original file is decoded.
        let it = WalkDir::new(root)
            .follow_links(false)
            .follow_root_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.file_name().eq_ignore_ascii_case(".ctp")
                    || e.file_name().to_string_lossy().starts_with(".ctp-tmp-")
                {
                    return false;
                }
                if e.file_type().is_symlink() || (e.file_type().is_dir() && junction(e.path())) {
                    unscanned.insert(key(e.path()));
                    return false;
                }
                true
            });
        for item in it {
            if store.cancel.load(Ordering::Acquire) {
                break;
            }
            let dir = match item {
                Ok(e) if e.file_type().is_dir() => e.into_path(),
                Ok(_) => continue,
                Err(e) => {
                    failed.insert(key(e.path().unwrap_or(root)));
                    status.errors.push(e.to_string());
                    continue;
                }
            };
            if !seen.insert(key(&dir)) {
                continue;
            }
            status.folders += 1;
            match read_metadata(&dir) {
                Err(e) => {
                    failed.insert(key(&dir));
                    status.errors.push(format!("{}：{e:#}", dir.display()));
                }
                Ok(m) => {
                    let mut accept = |path: PathBuf, folder: bool, entry: Entry| {
                        if !entry.meaningful() {
                            return;
                        }
                        if !entry.tags.is_empty() {
                            status.items += 1;
                        }
                        rows.insert(
                            key(&path),
                            Indexed {
                                path,
                                folder,
                                entry,
                            },
                        );
                    };
                    accept(dir.clone(), true, m.folder);
                    for (name, entry) in m.files {
                        accept(dir.join(name), false, entry);
                    }
                }
            }
            if status.folders == 1 || last.elapsed().as_millis() >= 250 {
                report(&status);
                last = std::time::Instant::now();
            }
        }
    }
    let mut l = store.lock()?;
    l.scanning = false;
    let touched = std::mem::take(&mut l.touched);
    let edited = std::mem::take(&mut l.edited_dirs);
    // Edits replace one metadata file. Only moves and deletions affect a subtree.
    let changed = |k: &str| edited.contains(k) || touched.iter().any(|root| within(k, root));
    if store.cancel.load(Ordering::Acquire) {
        status.cancelled = true;
        return Ok(status);
    }
    let invalid = l.status == "damaged";
    let mut next = l.rows.clone();
    let scope: Vec<_> = roots.iter().map(|r| key(r)).collect();
    // A junction skipped by WalkDir is not proof of deletion. Report only
    // skipped locations that actually have indexed records.
    if !unscanned.is_empty() {
        for row in l.rows.values() {
            if let Some(root) = row
                .owner()
                .ancestors()
                .find(|p| unscanned.contains(&key(p)))
            {
                if failed.insert(key(root)) {
                    status
                        .errors
                        .push(format!("略過連結位置，保留既有索引 {}", root.display()));
                }
            }
        }
    }
    // Preserve failed subtrees and changes committed while the index was being built.
    next.retain(|_, r| {
        let k = key(r.owner());
        changed(&k)
            || !scope.iter().any(|root| within(&k, root))
            || failed.iter().any(|root| within(&k, root))
    });
    for (k, row) in rows {
        if !changed(&key(row.owner())) {
            l.register(&row.path);
            next.insert(k, row);
        }
    }
    let old = std::mem::replace(&mut l.rows, next);
    l.status = if !failed.is_empty() || (!full && l.status != "ok") {
        "partial"
    } else {
        "ok"
    };
    l.dirty = true;
    if let Err(e) = l.ensure_tags().and_then(|_| l.flush()) {
        l.rows = old;
        l.status = if invalid { "damaged" } else { "partial" };
        return Err(e);
    }
    Ok(status)
}
#[tauri::command]
pub async fn rebuild_index(
    paths: Vec<String>,
    full: bool,
    app: tauri::AppHandle,
) -> Result<Progress, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<Store>();
        rebuild(&store, paths, full, |p| {
            let _ = app.emit("index-progress", p);
        })
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn browse_rebuild_reads_portable_records_without_writing_them() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store::open(tmp.path().join("app"))?;
        let root = tmp.path().join("books");
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty)?;
        let mut m = Metadata::default();
        m.folder.tags.push("existing".into());
        let path = ensure_ctp(&root)?.join("metadata.json");
        atomic_json(&path, &m)?;
        let before = std::fs::read(&path)?;
        let scope = vec![root.to_string_lossy().into_owned()];
        let report = rebuild(&store, scope.clone(), true, |_| {})?;
        assert_eq!(report.items, 1);
        assert!(report.errors.is_empty());
        assert!(!empty.join(".ctp").exists());
        assert_eq!(std::fs::read(&path)?, before);
        assert_eq!(store.lock()?.rows[&key(&root)].entry.tags, vec!["existing"]);
        std::fs::rename(&root, tmp.path().join("offline"))?;
        assert!(!rebuild(&store, scope, true, |_| {})?.errors.is_empty());
        assert_eq!(store.lock()?.rows[&key(&root)].entry.tags, vec!["existing"]);
        Ok(())
    }
}
