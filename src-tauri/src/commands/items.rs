use super::{external, filesystem};
use crate::{
    models::{FileItem, Item, Page},
    storage::*,
};
use anyhow::{ensure, Context, Result};
#[cfg(test)]
use std::fs;
use std::{collections::HashSet, path::Path};
use tauri::State;

#[derive(Default)]
pub(super) struct Filter {
    pub all: Vec<i64>,
    pub any: Vec<i64>,
    pub exclude: Vec<i64>,
    pub search: String,
    pub frequent: bool,
    pub scope: Option<String>,
    pub kind: Option<String>,
}
pub(super) fn query(
    lib: &mut Library,
    page: i64,
    size: i64,
    filter: Filter,
    sort: &str,
    asc: bool,
    focus: Option<i64>,
) -> Result<Page<Item>> {
    ensure!(page >= 0 && (1..=1000).contains(&size), "無效頁碼");
    let q = filter.search.trim().to_lowercase();
    let ids: std::collections::HashMap<_, _> = lib.tags.iter().map(|t| (&t.name, t.id)).collect();
    let scope = filter.scope.as_ref().map(|s| key(Path::new(s)));
    let mut hits: Vec<_> = lib
        .rows
        .iter()
        .filter_map(|(k, row)| {
            if row.entry.tags.is_empty()
                || scope.as_ref().is_some_and(|s| !within(k, s))
                || filter
                    .kind
                    .as_ref()
                    .is_some_and(|kind| (kind == "folder") != row.folder)
            {
                return None;
            }
            let count = lib.history.get(k).copied().unwrap_or_default();
            if filter.frequent && count == 0 {
                return None;
            }
            let has = |id: &i64| row.entry.tags.iter().any(|n| ids.get(n) == Some(id));
            if !filter.all.iter().all(has)
                || (!filter.any.is_empty() && !filter.any.iter().any(has))
                || filter.exclude.iter().any(has)
            {
                return None;
            }
            let name = row
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let searchable = if !q.contains('.') && !row.folder {
                name.rsplit_once('.')
                    .filter(|(n, _)| !n.is_empty())
                    .map_or(name.as_str(), |(s, _)| s)
            } else {
                &name
            };
            if !q.is_empty()
                && !searchable.contains(&q)
                && !row.entry.tags.iter().any(|n| n.to_lowercase().contains(&q))
            {
                return None;
            }
            Some((row, name, count, k))
        })
        .collect();
    hits.sort_unstable_by(|a, b| {
        let order = match sort {
            "fileSize" => a.0.entry.size.cmp(&b.0.entry.size),
            "fileModifiedAt" => a.0.entry.mtime.cmp(&b.0.entry.mtime),
            "openCount" => a.2.cmp(&b.2),
            _ => a.1.cmp(&b.1),
        };
        (if asc { order } else { order.reverse() }).then_with(|| a.3.cmp(b.3))
    });
    let number = focus
        .and_then(|id| lib.path(id).ok())
        .and_then(|p| hits.iter().position(|r| r.0.path == p))
        .map_or(page, |i| i as i64 / size);
    let total = hits.len() as i64;
    let rows: Vec<Indexed> = hits
        .into_iter()
        .skip(number.saturating_mul(size) as usize)
        .take(size as usize)
        .map(|r| r.0.clone())
        .collect();
    let content = rows
        .iter()
        .map(|r| lib.render(&r.path, r.folder, &r.entry, true))
        .collect();
    Ok(Page {
        content,
        total_pages: (total + size - 1) / size,
        total_elements: total,
        number,
        size,
    })
}
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn get_items(
    page: i64,
    size: i64,
    tag_ids: Option<Vec<i64>>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    source_path: Option<String>,
    item_type: Option<String>,
    include_missing: Option<bool>,
    search: Option<String>,
    frequent_only: Option<bool>,
    any_tag_ids: Option<Vec<i64>>,
    exclude_tag_ids: Option<Vec<i64>>,
    focus_item_id: Option<i64>,
    store: State<'_, Store>,
) -> Result<Page<Item>, String> {
    let _ = include_missing;
    store.browse(|l| {
        query(
            l,
            page,
            size,
            Filter {
                all: tag_ids.unwrap_or_default(),
                any: any_tag_ids.unwrap_or_default(),
                exclude: exclude_tag_ids.unwrap_or_default(),
                search: search.unwrap_or_default(),
                frequent: frequent_only.unwrap_or(false),
                scope: source_path,
                kind: item_type,
            },
            &sort_by.unwrap_or_default(),
            sort_dir.as_deref() == Some("asc"),
            focus_item_id,
        )
    })
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPage {
    pub content: Vec<Item>,
    pub next_after_id: Option<i64>,
    pub warnings: Vec<String>,
}
#[cfg(test)]
pub(super) fn directory(
    lib: &mut Library,
    dir: &Path,
    files: Vec<FileItem>,
) -> Result<DirectoryPage> {
    let meta = lib.read(dir).unwrap_or_default();
    let matches = external::candidates(lib, dir, &files, &meta).probe(&files, &meta);
    render_directory(lib, dir, files, matches)
}

fn render_directory(
    lib: &mut Library,
    dir: &Path,
    files: Vec<FileItem>,
    matches: external::Matches,
) -> Result<DirectoryPage> {
    let mut warnings = vec![];
    let mut originals = std::collections::HashMap::new();
    let mut data = Metadata::default();
    match lib.read(dir) {
        Err(e) => warnings.push(format!("{e:#}")),
        Ok(mut m) => {
            lib.ingest(dir, &m)?;
            originals = matches.resolve(lib, &files, &m);
            let plain: Vec<_> = files
                .iter()
                .filter(|f| !f.settling && !originals.contains_key(&f.name))
                .cloned()
                .collect();
            if lib.sync.view(dir).is_none() && !lib.scanning {
                if let Err(e) =
                    super::folder_rule_presets::apply_discovered(lib, dir, &plain, &mut m)
                {
                    warnings.push(format!("自動標籤未完成：{e:#}"));
                    m = lib.read(dir)?;
                }
            }
            data = m;
        }
    }
    let mut content = Vec::with_capacity(files.len());
    let mut live = HashSet::new();
    for f in files {
        let p = Path::new(&f.path);
        live.insert(key(p));
        let e = if f.is_dir {
            if let Some(r) = lib.rows.get(&key(p)).filter(|r| r.folder) {
                r.entry.clone()
            } else {
                Entry::default()
            }
        } else {
            data.files.remove(&f.name).unwrap_or_else(|| Entry {
                size: f.file_size.map(|v| v as i64),
                mtime: f.modified_seconds,
                ..Default::default()
            })
        };
        let mut item = lib.render(p, f.is_dir, &e, true);
        if let Some(list) = originals.remove(&f.name) {
            item.originals = list;
        }
        content.push(item);
    }
    for (name, e) in data.files {
        let path = dir.join(name);
        if !live.contains(&key(&path)) && matches!(path.try_exists(), Ok(false)) {
            content.push(lib.render(&path, false, &e, false));
        }
    }
    Ok(DirectoryPage {
        content,
        next_after_id: None,
        warnings,
    })
}
#[tauri::command]
pub async fn get_directory_items(
    path: String,
    after_id: Option<i64>,
    app: tauri::AppHandle,
) -> Result<DirectoryPage, String> {
    use tauri::Manager;
    if after_id.is_some() {
        return Ok(DirectoryPage {
            content: vec![],
            next_after_id: None,
            warnings: vec![],
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        let files = filesystem::list(p).map_err(|e| e.to_string())?;
        let store = app.state::<Store>();
        let meta = store
            .lock()
            .map_err(|e| e.to_string())?
            .sync
            .view(p)
            .cloned()
            .or_else(|| read_metadata(p).ok())
            .unwrap_or_default();
        let stable: std::borrow::Cow<'_, [FileItem]> = if files.iter().any(|f| f.settling) {
            std::borrow::Cow::Owned(files.iter().filter(|f| !f.settling).cloned().collect())
        } else {
            std::borrow::Cow::Borrowed(&files)
        };
        let candidates = {
            let lib = store.lock().map_err(|e| e.to_string())?;
            external::candidates(&lib, p, &stable, &meta)
        };
        let matches = candidates.probe(&stable, &meta);
        store.browse(|l| render_directory(l, p, files, matches))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn get_item(id: i64, store: State<'_, Store>) -> Result<Item, String> {
    store.browse(|l| l.item(&l.path(id)?))
}
#[tauri::command]
pub async fn get_item_by_path(
    path: String,
    store: State<'_, Store>,
) -> Result<Option<Item>, String> {
    store.browse(|l| {
        let p = Path::new(&path);
        if !p.try_exists()? {
            return Ok(None);
        }
        Ok(Some(l.item(p)?))
    })
}

pub(super) fn rename(lib: &mut Library, id: i64, name: &str) -> Result<Item> {
    let old = lib.path(id)?;
    super::transfer::validate_path(&old)?;
    lib.sync.check_path(&old)?;
    let dir = old.parent().context("無法重新命名根目錄")?;
    let folder = old.is_dir();
    let name = name.trim();
    ensure!(valid_name(name), "名稱無效");
    let new = if !folder && Path::new(name).extension().is_none() && old.extension().is_some() {
        old.with_file_name(name)
            .with_extension(old.extension().unwrap())
    } else {
        old.with_file_name(name)
    };
    lib.sync.check_path(&new)?;
    if old == new {
        return lib.item(&old);
    }
    ensure!(!new.try_exists()? || key(&old) == key(&new), "名稱已存在");
    // Even a browse-only folder may already contain labels from another PC.
    // Examine the actual sidecar before touching the filename.
    let mut m = read_folder(dir)?;
    let managed = lib.policy.managed(dir);
    let before = m.resolve_name(&old)?;
    let after = file_name(&new)?;
    ensure!(!m.files.contains_key(&after), "已有同名紀錄，請先確認異動");
    let mut changed = false;
    let (extra, hits) = if folder {
        Default::default()
    } else {
        super::destination_tags(lib, &new)?
    };
    if !folder {
        super::transfer::check_file_removal(lib, &old, &m)?;
        super::transfer::check_file_removal(lib, &new, &m)?;
        if let Some(e) = m.files.remove(&before) {
            m.files.insert(after.clone(), e);
            changed = true;
        }
        if !extra.is_empty() {
            m.files.entry(after.clone()).or_default().tags.extend(extra);
            changed = true;
        }
        if m.evaluated.remove(&before) || super::folder_rule_presets::effective(lib, dir)?.is_some()
        {
            m.evaluated.insert(after.clone());
            changed = true;
        }
    } else if let Some(preset) = m.preset.as_mut() {
        // Preserve an existing child's independent binding (including "none").
        // A new folder using its old name should inherit just like any new child.
        if preset.known_children.remove(&before) {
            preset.known_children.insert(after.clone());
            changed = true;
        }
    }
    let cover = m.files.get(&after).and_then(|e| e.cover.clone());
    let thumbnail = if folder || !managed {
        None
    } else {
        crate::thumbnail_cache::take_copy(&old, cover.as_deref())
    };
    let mark = super::undo::stamp(&old)?;
    if folder {
        mark.require_write(&lib.policy, &old)?;
        mark.require_write(&lib.policy, &new)?;
    }
    super::undo::rename_no_replace(&old, &new)?;
    if changed {
        if let Err(e) = lib.commit(dir, m) {
            let saved = lib.read(dir)?;
            let recorded = if folder {
                saved
                    .preset
                    .as_ref()
                    .is_some_and(|p| p.known_children.contains(&after))
            } else {
                saved.files.contains_key(&after) || saved.evaluated.contains(&after)
            };
            if !recorded {
                super::undo::rename_no_replace(&new, &old)
                    .context("改名後儲存失敗，檔名無法還原")?;
            } else {
                super::undo::renamed(&old, &new, mark);
            }
            return Err(e);
        }
    }
    super::undo::renamed(&old, &new, mark);
    if !folder && managed {
        let _ = crate::thumbnail_cache::put_copy(&new, cover.as_deref(), thumbnail.as_deref());
    }
    if folder {
        lib.policy.relocate(&old, &new)?;
        let from = key(&old);
        if lib.scanning {
            lib.touched.insert(from.clone());
            lib.touched.insert(key(&new));
        }
        let keys: Vec<_> = lib
            .rows
            .keys()
            .filter(|k| within(k, &from))
            .cloned()
            .collect();
        for k in keys {
            let mut row = lib.rows.remove(&k).unwrap();
            // The prefix matched by Windows key, even if another caller used
            // different casing. Preserve case of all descendant components.
            row.path = new.join(
                row.path
                    .components()
                    .skip(old.components().count())
                    .collect::<std::path::PathBuf>(),
            );
            lib.register(&row.path);
            lib.rows.insert(key(&row.path), row);
        }
        lib.dirty = true;
    }
    external::relocate_history(lib, &old, &new)?;
    if folder {
        let (labels, groups) = super::destination_tags(lib, &new)?;
        if !labels.is_empty() {
            lib.edit(&new, |e| e.tags.extend(labels))?;
            super::assign_groups(lib, groups)?;
        }
    } else {
        super::assign_groups(lib, hits)?;
    }
    lib.item(&new)
}
#[tauri::command]
pub async fn rename_item(id: i64, name: String, store: State<'_, Store>) -> Result<Item, String> {
    let _guard = super::transfer::exclusive().map_err(|e| e.to_string())?;
    store.run(|lib| rename(lib, id, &name))
}

#[cfg(test)]
mod regression_tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn all_offline_keeps_tag_id_and_name() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let books = tmp.path().join("books");
        fs::create_dir(&books)?;
        lib.edit(&books, |e| e.tags.push("keep".into()))?;
        let id = lib.tags[0].id;
        fs::rename(&books, tmp.path().join("offline"))?;
        assert!(super::super::tags::rewrite(&mut lib, id, Some("other"), false).is_err());
        assert_eq!(lib.tags.len(), 1);
        assert_eq!((lib.tags[0].id, lib.tags[0].name.as_str()), (id, "keep"));
        Ok(())
    }
    #[test]
    fn folder_rename_marks_both_trees_during_rebuild() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let books = tmp.path().join("books");
        let file = books.join("work.zip");
        fs::create_dir(&books)?;
        fs::write(&file, b"A")?;
        lib.edit(&file, |e| e.tags.push("keep".into()))?;
        lib.scanning = true;
        let id = lib.register(&books);
        rename(&mut lib, id, "moved")?;
        let moved = tmp.path().join("moved");
        assert!(lib.touched.contains(&key(&books)));
        assert!(lib.touched.contains(&key(&moved)));
        assert!(lib.rows.contains_key(&key(&moved.join("work.zip"))));
        Ok(())
    }
    #[test]
    fn stale_candidate_ignored_when_source_changes_during_hash() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let books = tmp.path().join("books");
        fs::create_dir(&books)?;
        let original = books.join("a.zip");
        let moved = books.join("b.zip");
        fs::write(&original, b"A")?;
        let hash = external::hash(&original);
        lib.edit(&original, |e| {
            e.tags.push("keep".into());
            e.fingerprint = hash;
        })?;
        fs::rename(&original, &moved)?;
        let files = filesystem::list(&books)?;
        let meta = lib.read(&books)?;
        let pending = external::candidates(&lib, &books, &files, &meta);
        external::forget(&mut lib, &original)?;
        let matches = pending.probe(&files, &meta);
        let page = render_directory(&mut lib, &books, files, matches)?;
        assert!(page.content[0].originals.is_empty());
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn case_only_external_rename_retains_labels_and_one_record() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let books = tmp.path().join("books");
        fs::create_dir(&books)?;
        let old = books.join("Old.zip");
        let new = books.join("old.zip");
        fs::write(&old, b"A")?;
        lib.edit(&old, |e| e.tags.push("keep".into()))?;
        let stale_id = lib.register(&old);
        fs::rename(&old, &new)?;
        let tag = super::super::tags::create(&mut lib, "new")?;
        super::super::tags::batch(&mut lib, vec![stale_id], tag.id, true)?;
        lib.edit(&old, |e| e.category = Some("edited".into()))?;
        let item = lib.item(&old)?;
        assert_eq!(item.name, "old.zip");
        assert_eq!(item.tags.len(), 2);
        assert_eq!(item.category.as_deref(), Some("edited"));
        let page = directory(&mut lib, &books, filesystem::list(&books)?)?;
        assert_eq!(page.content[0].tags[0].name, "keep");
        let data = lib.read(&books)?;
        assert_eq!(data.files.len(), 1);
        assert_eq!(data.files.values().next().unwrap().tags.len(), 2);
        Ok(())
    }
}
