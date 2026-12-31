use crate::{models::Tag, storage::*};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use tauri::State;

#[tauri::command]
pub async fn get_tags(store: State<'_, Store>) -> Result<Vec<Tag>, String> {
    store.browse(|lib| {
        let mut tags = lib.tags.clone();
        tags.sort_by_key(|t| t.name.to_lowercase());
        Ok(tags)
    })
}
#[tauri::command]
pub async fn search_tags(query: String, store: State<'_, Store>) -> Result<Vec<Tag>, String> {
    Ok(get_tags(store)
        .await?
        .into_iter()
        .filter(|t| t.name.to_lowercase().contains(&query.to_lowercase()))
        .take(10)
        .collect())
}
#[tauri::command]
pub async fn get_tag_counts(store: State<'_, Store>) -> Result<Vec<serde_json::Value>, String> {
    store.browse(|lib| {
        let mut counts = BTreeMap::new();
        for row in lib.rows.values() {
            for name in &row.entry.tags {
                *counts.entry(name).or_insert(0usize) += 1;
            }
        }
        Ok(lib
            .tags
            .iter()
            .map(|t| json!({"id":t.id,"count":counts.get(&t.name).copied().unwrap_or_default()}))
            .collect())
    })
}
#[tauri::command]
pub async fn legacy_tag_map(store: State<'_, Store>) -> Result<BTreeMap<String, String>, String> {
    store.browse(|lib| Ok(load_json(&lib.root.join("legacy-tags.json"))?.unwrap_or_default()))
}

fn save_catalog(lib: &mut Library, next: Vec<Tag>) -> Result<()> {
    atomic_json(&lib.root.join("tags.json"), &next)?;
    lib.tags = next;
    lib.dirty = true;
    Ok(())
}
pub(super) fn create(lib: &mut Library, name: &str) -> Result<Tag> {
    let name = name.trim();
    ensure!(!name.is_empty(), "請輸入標籤名稱");
    if let Some(t) = lib.tags.iter().find(|t| t.name == name) {
        return Ok(t.clone());
    }
    let mut tags = lib.tags.clone();
    let tag = Tag {
        id: lib.next_tag_id()?,
        name: name.into(),
    };
    tags.push(tag.clone());
    save_catalog(lib, tags)?;
    Ok(tag)
}
#[tauri::command]
pub async fn create_tag(name: String, store: State<'_, Store>) -> Result<Tag, String> {
    store.run(|lib| create(lib, &name))
}
#[tauri::command]
pub async fn delete_empty_tags(store: State<'_, Store>) -> Result<usize, String> {
    store.run(|lib| {
        ensure!(
            lib.status == "ok" && !lib.scanning,
            "請先完成索引重建再清理空標籤"
        );
        let active: BTreeSet<_> = lib
            .rows
            .values()
            .flat_map(|r| r.entry.tags.iter())
            .collect();
        let next: Vec<_> = lib
            .tags
            .iter()
            .filter(|t| active.contains(&t.name))
            .cloned()
            .collect();
        let removed = lib
            .tags
            .iter()
            .filter(|t| !active.contains(&t.name))
            .map(|t| t.id)
            .collect::<Vec<_>>();
        let n = lib.tags.len() - next.len();
        if n != 0 {
            save_catalog(lib, next)?;
            super::tag_groups::remap_members(lib, &removed, None, false)?;
        }
        Ok(n)
    })
}
fn update(e: &mut Entry, tag: &str, add: bool) -> bool {
    if e.tags.iter().any(|s| s == tag) == add {
        return false;
    }
    if add {
        e.tags.push(tag.to_string())
    } else {
        e.tags.retain(|s| s != tag)
    }
    true
}
pub(super) fn check_failures(errors: Vec<String>) -> Result<()> {
    ensure!(
        errors.is_empty(),
        "未完成 {} 個位置，其餘已儲存：\n{}",
        errors.len(),
        errors.join("\n")
    );
    Ok(())
}
#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagBatchReport {
    updated: Vec<PathBuf>,
    skipped: usize,
    failures: Vec<String>,
}

fn names(lib: &Library, ids: &[i64]) -> Result<BTreeSet<String>> {
    ids.iter()
        .map(|id| {
            lib.tags
                .iter()
                .find(|t| t.id == *id)
                .map(|t| t.name.clone())
                .context("標籤不存在，請重新選擇")
        })
        .collect()
}

fn multi(
    lib: &mut Library,
    paths: Vec<PathBuf>,
    labels: BTreeSet<String>,
    mode: &str,
) -> Result<TagBatchReport> {
    ensure!(matches!(mode, "add" | "remove" | "clear"), "未知的標籤操作");
    ensure!(
        !paths.is_empty() && (mode == "clear" || !labels.is_empty()),
        "請選取項目及標籤"
    );
    let mut by_dir: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for path in paths {
        ensure!(
            path.is_absolute()
                && !path
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(".ctp")
                        || c == std::path::Component::ParentDir),
            "無效路徑"
        );
        if !seen.insert(key(&path)) {
            continue;
        }
        let dir = if path.is_dir() {
            path.clone()
        } else {
            path.parent().context("找不到上層資料夾")?.to_owned()
        };
        by_dir.entry(dir).or_default().push(path);
    }
    let mut report = TagBatchReport::default();
    for (dir, paths) in by_dir {
        let result = (|| -> Result<Vec<PathBuf>> {
            lib.policy.require_write(&dir)?;
            let mut m = lib.read(&dir)?;
            let mut changed = vec![];
            #[cfg(windows)]
            let current: BTreeMap<_, _> = m
                .files
                .keys()
                .chain(&m.evaluated)
                .map(|n| (n.to_lowercase(), n.clone()))
                .collect();
            for p in &paths {
                let stat = std::fs::metadata(p).with_context(|| p.display().to_string())?;
                ensure!((p == &dir) == stat.is_dir(), "項目類型已變更");
                let e = if p == &dir {
                    &mut m.folder
                } else {
                    let filename = file_name(p)?;
                    #[cfg(windows)]
                    let filename = current
                        .get(&filename.to_lowercase())
                        .cloned()
                        .unwrap_or(filename);
                    let e = m.files.entry(filename).or_default();
                    if e.size.is_none() {
                        e.stamp(&stat);
                    }
                    e
                };
                let before = e.tags.len();
                if mode == "clear" {
                    e.tags.clear();
                } else {
                    for label in &labels {
                        update(e, label, mode == "add");
                    }
                }
                if e.tags.len() != before {
                    changed.push(p.clone());
                }
            }
            if !changed.is_empty() {
                lib.commit(&dir, m)?;
            }
            Ok(changed)
        })();
        match result {
            Ok(changed) => {
                report.skipped += paths.len() - changed.len();
                report.updated.extend(changed);
            }
            Err(e) => report
                .failures
                .extend(paths.iter().map(|p| format!("{}：{e:#}", p.display()))),
        }
    }
    Ok(report)
}

pub(super) fn batch(lib: &mut Library, ids: Vec<i64>, tag_id: i64, add: bool) -> Result<usize> {
    let paths = ids
        .into_iter()
        .map(|id| lib.path(id))
        .collect::<Result<Vec<_>>>()?;
    let labels = names(lib, &[tag_id])?;
    let report = multi(lib, paths, labels, if add { "add" } else { "remove" })?;
    check_failures(report.failures)?;
    Ok(report.updated.len())
}

#[tauri::command]
pub async fn apply_tags_by_path(
    paths: Vec<PathBuf>,
    tag_ids: Vec<i64>,
    mode: String,
    name: Option<String>,
    store: State<'_, Store>,
) -> Result<TagBatchReport, String> {
    store.run(|lib| {
        let mut labels = names(lib, &tag_ids)?;
        if let Some(name) = name {
            ensure!(mode == "add" && !name.trim().is_empty(), "請輸入標籤名稱");
            // The catalog is populated by commit only for successfully tagged items.
            labels.insert(name.trim().to_owned());
        }
        multi(lib, paths, labels, &mode)
    })
}

// Global deletion uses the actual folder document under the store lock.
// Commit each affected directory once. Keep all requested catalog entries
// and group memberships when any location cannot be updated.
fn erase(lib: &mut Library, ids: &[i64]) -> Result<TagBatchReport> {
    ensure!(lib.status != "damaged" && !lib.scanning, "請先完成索引重建");
    ensure!(!ids.is_empty(), "未選取標籤");
    let labels = names(lib, ids)?;
    let mut dirs: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for r in lib
        .rows
        .values()
        .filter(|r| r.entry.tags.iter().any(|t| labels.contains(t)))
    {
        dirs.entry(r.owner().to_owned())
            .or_default()
            .push(r.path.clone());
    }
    let mut report = TagBatchReport::default();
    for (dir, known) in dirs {
        let result = (|| -> Result<Vec<PathBuf>> {
            lib.policy.require_write(&dir)?;
            let mut m = lib.read(&dir)?;
            ensure!(
                dir.join(".ctp/metadata.json").try_exists()?,
                "找不到原始標籤資料"
            );
            let mut changed = vec![];
            let mut remove = |path: PathBuf, e: &mut Entry| {
                let before = e.tags.len();
                e.tags.retain(|name| !labels.contains(name));
                if before != e.tags.len() {
                    changed.push(path);
                }
            };
            remove(dir.clone(), &mut m.folder);
            for (name, e) in &mut m.files {
                remove(dir.join(name), e);
            }
            if changed.is_empty() {
                lib.ingest(&dir, &m)?;
            } else {
                lib.commit(&dir, m)?;
            }
            Ok(changed)
        })();
        match result {
            Ok(updated) => {
                report.skipped += known.len().saturating_sub(updated.len());
                report.updated.extend(updated);
            }
            Err(e) => report
                .failures
                .extend(known.iter().map(|p| format!("{}：{e:#}", p.display()))),
        }
    }
    if lib.status != "ok" {
        report
            .failures
            .push("索引尚未完整，可能還有其他位置。請重建後重試。".into());
    }
    if report.failures.is_empty() {
        let mut tags = lib.tags.clone();
        tags.retain(|t| !ids.contains(&t.id));
        save_catalog(lib, tags)?;
        super::tag_groups::remap_members(lib, ids, None, false)?;
    }
    Ok(report)
}

#[tauri::command]
pub async fn delete_tags_global(
    tag_ids: Vec<i64>,
    store: State<'_, Store>,
) -> Result<TagBatchReport, String> {
    store.run(|lib| erase(lib, &tag_ids))
}
#[tauri::command]
pub async fn set_items_tag(
    item_ids: Vec<i64>,
    tag_id: i64,
    add: bool,
    store: State<'_, Store>,
) -> Result<usize, String> {
    store.run(|lib| batch(lib, item_ids, tag_id, add))
}
#[tauri::command]
pub async fn tag_item(item_id: i64, tag_id: i64, store: State<'_, Store>) -> Result<(), String> {
    set_items_tag(vec![item_id], tag_id, true, store)
        .await
        .map(|_| ())
}
#[tauri::command]
pub async fn untag_item(item_id: i64, tag_id: i64, store: State<'_, Store>) -> Result<(), String> {
    set_items_tag(vec![item_id], tag_id, false, store)
        .await
        .map(|_| ())
}

fn rewrite_dir(lib: &mut Library, dir: &Path, from: &str, to: Option<&str>) -> Result<()> {
    lib.policy.require_write(dir)?;
    let mut m = lib.read(dir)?;
    ensure!(
        dir.join(".ctp/metadata.json").try_exists()?,
        "找不到原始標籤資料"
    );
    let mut changed = false;
    for e in m.files.values_mut().chain(std::iter::once(&mut m.folder)) {
        if update(e, from, false) {
            if let Some(new) = to {
                update(e, new, true);
            }
            changed = true;
        }
    }
    if changed {
        lib.commit(dir, m)
    } else {
        lib.ingest(dir, &m)
    }
}
pub(super) fn rewrite(lib: &mut Library, id: i64, to: Option<&str>, merge: bool) -> Result<()> {
    ensure!(lib.status != "damaged" && !lib.scanning, "請先完成索引重建");
    let from = lib
        .tags
        .iter()
        .find(|t| t.id == id)
        .context("標籤不存在")?
        .name
        .clone();
    if to == Some(&from) {
        return Ok(());
    }
    if let Some(n) = to {
        ensure!(!n.is_empty(), "名稱不可留空");
        ensure!(
            merge || !lib.tags.iter().any(|t| t.name == n),
            "此標籤已存在"
        );
    }
    let dirs: BTreeSet<_> = lib
        .rows
        .values()
        .filter(|r| r.entry.tags.contains(&from))
        .map(|r| r.owner().to_owned())
        .collect();
    let targets = dirs.len();
    let mut errors = Vec::new();
    for dir in dirs {
        if let Err(e) = rewrite_dir(lib, &dir, &from, to) {
            errors.push(format!("{}：{e:#}", dir.display()));
        }
    }
    if targets != 0 && errors.len() == targets {
        anyhow::bail!(
            "所有位置都無法更新，標籤名稱與識別碼保持不變。\n{}",
            errors.join("\n")
        );
    }
    if lib.status != "ok" {
        errors.push("索引尚未完整，請重建後重試。".into());
    }
    if !errors.is_empty() {
        // Keep the old identity, filters and memberships for all untouched
        // locations. The new name has its own ID from successful commits.
        if let Some(dest) = lib.tags.iter().find(|t| Some(t.name.as_str()) == to) {
            super::tag_groups::remap_members(lib, &[id], Some(dest.id), true)?;
        }
        return check_failures(errors);
    }
    let mut tags = lib.tags.clone();
    if let Some(n) = to.filter(|_| !merge) {
        // A complete rename preserves the original local ID for saved filters.
        tags.retain(|t| t.name != n);
        tags.iter_mut().find(|t| t.id == id).unwrap().name = n.into();
    } else {
        tags.retain(|t| t.id != id);
    }
    save_catalog(lib, tags)?;
    lib.ensure_tags()?;
    if merge {
        let dest = lib
            .tags
            .iter()
            .find(|t| Some(t.name.as_str()) == to)
            .context("合併目標不存在")?
            .id;
        super::tag_groups::remap_members(lib, &[id], Some(dest), false)?;
    }
    Ok(())
}
#[tauri::command]
pub async fn rename_tag(id: i64, name: String, store: State<'_, Store>) -> Result<Tag, String> {
    store.run(|lib| {
        rewrite(lib, id, Some(name.trim()), false)?;
        Ok(lib.tags.iter().find(|t| t.id == id).unwrap().clone())
    })
}
#[tauri::command]
pub async fn merge_tags(
    source_id: i64,
    target_id: i64,
    store: State<'_, Store>,
) -> Result<(), String> {
    store.run(|lib| {
        let target = lib
            .tags
            .iter()
            .find(|t| t.id == target_id)
            .context("目標不存在")?
            .name
            .clone();
        rewrite(lib, source_id, Some(&target), true)
    })
}
#[tauri::command]
pub async fn delete_tag(id: i64, store: State<'_, Store>) -> Result<(), String> {
    store.run(|lib| check_failures(erase(lib, &[id])?.failures))
}

#[cfg(test)]
mod batch_tests {
    use super::*;
    use std::fs;

    #[test]
    fn three_by_three_idempotent_and_clear_preserves_category() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let paths: Vec<_> = ["a.zip", "b.zip", "c.zip"]
            .iter()
            .map(|name| tmp.path().join(name))
            .collect();
        for p in &paths {
            fs::write(p, b"data")?;
        }
        lib.edit(&paths[0], |e| {
            e.tags.push("original".into());
            e.category = Some("untouched".into());
        })?;
        let labels = BTreeSet::from(["A".into(), "B".into(), "C".into()]);
        let mut repeated = paths.clone();
        repeated.push(paths[0].clone());
        let report = multi(&mut lib, repeated, labels.clone(), "add")?;
        assert_eq!(report.updated.len(), 3);
        assert_eq!(multi(&mut lib, paths.clone(), labels, "add")?.skipped, 3);
        assert_eq!(lib.item(&paths[0])?.tags.len(), 4);
        for p in &paths[1..] {
            assert_eq!(lib.item(p)?.tags.len(), 3);
        }
        let cleared = multi(&mut lib, paths.clone(), BTreeSet::new(), "clear")?;
        assert_eq!(cleared.updated.len(), 3);
        assert_eq!(lib.item(&paths[0])?.category.as_deref(), Some("untouched"));
        assert!(lib.item(&paths[0])?.tags.is_empty());
        Ok(())
    }
    #[test]
    fn global_delete_keeps_unavailable_links_and_group_memberships() -> Result<()> {
        use super::super::tag_groups::{change, GroupChange};
        let tmp = tempfile::tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let one = tmp.path().join("one");
        let two = tmp.path().join("two");
        let offline = tmp.path().join("offline");
        for p in [&one, &two] {
            fs::create_dir(p)?;
            lib.edit(p, |e| e.tags = vec!["A".into()])?;
        }
        let id = lib.tags[0].id;
        let group = change(
            &mut lib,
            GroupChange::Create {
                name: "keep".into(),
                parent_id: None,
            },
        )?;
        let folder = group[0].id;
        change(
            &mut lib,
            GroupChange::Members {
                id: folder,
                tag_ids: vec![id],
                add: true,
            },
        )?;
        fs::rename(&two, &offline)?;
        let result = erase(&mut lib, &[id])?;
        assert_eq!(result.updated, vec![one]);
        assert_eq!(result.failures.len(), 1);
        assert_eq!(lib.tags[0].id, id);
        assert_eq!(lib.read(&offline)?.folder.tags, vec!["A"]);
        let groups = change(
            &mut lib,
            GroupChange::Expand {
                id: folder,
                expanded: true,
            },
        )?;
        assert_eq!(groups[0].tag_ids, BTreeSet::from([id]));
        fs::rename(&offline, &two)?;
        let result = erase(&mut lib, &[id])?;
        assert!(result.failures.is_empty());
        assert!(lib.tags.is_empty());
        let groups = change(
            &mut lib,
            GroupChange::Expand {
                id: folder,
                expanded: true,
            },
        )?;
        assert!(groups[0].tag_ids.is_empty());
        Ok(())
    }

    #[test]
    fn damaged_metadata_preserves_names_ids_and_associations() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store::open(tmp.path().join("app"))?;
        let mut lib = store.lock()?;
        let fixed = tmp.path().join("fixed");
        let editable = tmp.path().join("tags");
        for dir in [&fixed, &editable] {
            fs::create_dir(dir)?;
            let mut data = Metadata::default();
            data.folder.tags.push("shared".into());
            atomic_json(&ensure_ctp(dir)?.join("metadata.json"), &data)?;
            lib.ingest(dir, &data)?;
        }
        fs::write(fixed.join(".ctp/metadata.json"), "unreadable")?;
        let original = fs::read(fixed.join(".ctp/metadata.json"))?;
        let id = lib.tags[0].id;
        lib.policy.set(&editable, Some(crate::policy::Mode::Tags))?;
        let paths = vec![fixed.clone(), editable.clone()];
        let result = multi(
            &mut lib,
            paths.clone(),
            BTreeSet::from(["extra".into()]),
            "add",
        )?;
        assert_eq!(result.updated, vec![editable.clone()]);
        assert_eq!(result.failures.len(), 1);
        assert!(rewrite(&mut lib, id, Some("renamed"), false).is_err());
        assert!(lib.tags.iter().any(|t| t.id == id && t.name == "shared"));
        assert!(lib.read(&editable)?.folder.tags.contains(&"renamed".into()));
        assert_eq!(erase(&mut lib, &[id])?.failures.len(), 1);
        assert!(lib.tags.iter().any(|t| t.id == id && t.name == "shared"));
        let result = multi(&mut lib, paths, BTreeSet::new(), "clear")?;
        assert_eq!(result.updated, vec![editable]);
        assert_eq!(result.failures.len(), 1);
        assert_eq!(fs::read(fixed.join(".ctp/metadata.json"))?, original);
        Ok(())
    }
}
