use super::{
    folder_rule_presets::{selection, Compiled},
    tag_groups::{assign_groups, GroupHits},
};
use crate::storage::{file_name, Library, Metadata};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleChoice {
    path: String,
    #[serde(default)]
    pub(super) preset_ids: Vec<i64>,
    #[serde(default)]
    pub(super) paths: Vec<PathBuf>,
    #[serde(default)]
    excluded: Vec<PathBuf>,
    #[serde(default = "yes")]
    pub(super) files: bool,
    #[serde(default)]
    pub(super) folders: bool,
    pub(super) preset_id: Option<i64>,
    pub(super) recursive: bool,
    pub(super) existing: bool,
    clear: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    path: PathBuf,
    added: Vec<String>,
    removed: Vec<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FolderPlan {
    snapshot: String,
    files: usize,
    folders: usize,
    changes: Vec<Change>,
}

pub(super) struct Batch {
    pub(super) preview: FolderPlan,
    writes: Vec<(PathBuf, Metadata, GroupHits)>,
}

fn yes() -> bool {
    true
}
pub(super) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

pub(super) fn build(lib: &Library, input: &RuleChoice) -> Result<Batch> {
    use std::collections::BTreeMap;
    let preset = selection(lib, input)?;
    let compiled = Compiled::new(lib, &preset)?;
    let manual = !input.paths.is_empty();
    ensure!(!manual || !compiled.sets.is_empty(), "請選擇規則集");
    ensure!(
        !input.clear || (input.existing && !compiled.sets.is_empty()),
        "覆蓋需要選擇規則"
    );
    let mut state = Sha256::new();
    state.update(serde_json::to_vec(&(
        &input.path,
        &input.paths,
        &preset,
        input.recursive,
        input.existing,
        input.clear,
        &lib.rules.types,
    ))?);
    let mut preview = FolderPlan::default();
    let mut edits: BTreeMap<PathBuf, (Metadata, GroupHits)> = BTreeMap::new();
    let root = Path::new(&input.path);
    let mut dirs = if manual {
        vec![]
    } else {
        vec![root.to_owned()]
    };
    let mut targets = input.paths.clone();
    while let Some(dir) = dirs.pop() {
        ensure!(
            dir.is_absolute() && dir.is_dir() && !is_link(&fs::symlink_metadata(&dir)?),
            "無效資料夾 {}",
            dir.display()
        );
        lib.policy.require_write(&dir)?;
        let mut data = lib.read(&dir)?;
        let old = super::folder_rule_presets::binding(&dir, &data)?;
        let mut next = preset.clone();
        // Recursive assignments add bindings without replacing other sets on descendants.
        if dir != root {
            if let Some(p) = old.clone().filter(|p| p.preset_type_id > 0) {
                let ids: Vec<_> = std::iter::once(&next)
                    .chain(&next.additional)
                    .map(|b| b.preset_type_id)
                    .collect();
                for mut binding in std::iter::once(p.clone()).chain(p.additional) {
                    if !ids.contains(&binding.preset_type_id) {
                        binding.additional.clear();
                        binding.known_children.clear();
                        next.additional.push(binding);
                    }
                }
            }
        }
        let mut paths = fs::read_dir(&dir)?
            .map(|e| e.map(|x| x.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.sort();
        state.update(serde_json::to_vec(&(&dir, &data, &paths))?);
        preview.folders += 1;
        data.evaluated.clear();
        for path in paths {
            if path.file_name().is_some_and(|n| {
                n.eq_ignore_ascii_case(".ctp") || n.to_string_lossy().starts_with(".ctp-tmp-")
            }) {
                continue;
            }
            let name = file_name(&path)?;
            let meta = fs::symlink_metadata(&path)?;
            if is_link(&meta) {
                continue;
            }
            if meta.is_dir() {
                next.known_children.insert(name.clone());
                if input.recursive && next.preset_type_id > 0 {
                    dirs.push(path.clone());
                } else if let Some(prev) = old.as_ref().filter(|p| {
                    p.preset_type_id > 0
                        && (p.independent || p.apply_to_subfolders)
                        && !p.known_children.contains(&name)
                }) {
                    let mut child = lib.read(&path)?;
                    if child.preset.is_none() {
                        let mut frozen = prev.clone();
                        frozen.known_children.clear();
                        child.preset = Some(frozen);
                        edits.insert(path.clone(), (child, GroupHits::new()));
                    }
                }
            } else if meta.is_file() && next.preset_type_id > 0 {
                data.evaluated.insert(name.clone());
            } else {
                continue;
            }
            if compiled.matches(&name, meta.is_dir()) {
                if input.existing {
                    targets.push(path)
                } else {
                    preview.files += 1
                }
            }
        }
        data.preset = Some(next);
        edits.insert(dir, (data, GroupHits::new()));
    }
    targets.sort();
    targets.dedup();
    let excluded: std::collections::BTreeSet<_> = input.excluded.iter().collect();
    for path in targets {
        let meta = fs::symlink_metadata(&path)?;
        ensure!(
            path.is_absolute() && !is_link(&meta),
            "不支援連結或相對路徑"
        );
        let folder = meta.is_dir();
        let name = file_name(&path)?;
        let dir = if folder {
            path.as_path()
        } else {
            path.parent().context("缺少資料夾")?
        };
        lib.policy.require_write(dir)?;
        preview.files += 1;
        let mut hits = GroupHits::new();
        let desired = compiled.labels(&name, folder, &mut hits);
        if desired.is_empty() {
            continue;
        }
        if !edits.contains_key(dir) {
            edits.insert(dir.to_owned(), (lib.read(dir)?, GroupHits::new()));
        }
        let (data, groups) = edits.get_mut(dir).unwrap();
        let current = if folder {
            data.folder.tags.clone()
        } else {
            data.files
                .get(&name)
                .map(|e| e.tags.clone())
                .unwrap_or_default()
        };
        state.update(serde_json::to_vec(&(
            &path,
            &current,
            meta.len(),
            meta.modified()?,
        ))?);
        let added: Vec<_> = desired
            .iter()
            .filter(|t| !current.contains(t))
            .cloned()
            .collect();
        let removed: Vec<_> = current
            .iter()
            .filter(|t| input.clear && !desired.contains(t))
            .cloned()
            .collect();
        if excluded.contains(&path) {
            continue;
        }
        groups.extend(hits);
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        let entry = if folder {
            &mut data.folder
        } else {
            data.files.entry(name).or_default()
        };
        if !folder && entry.size.is_none() {
            entry.stamp(&meta);
        }
        entry.tags.retain(|t| !removed.contains(t));
        entry.tags.extend(added.iter().cloned());
        preview.changes.push(Change {
            path,
            added,
            removed,
        });
    }
    let writes = edits
        .into_iter()
        .map(|(dir, (data, hits))| (dir, data, hits))
        .collect();
    preview.snapshot = format!("{:x}", state.finalize());
    Ok(Batch { preview, writes })
}

pub(super) fn apply(
    lib: &mut Library,
    input: &RuleChoice,
    expected: Option<String>,
) -> Result<FolderPlan> {
    let batch = build(lib, input)?;
    if let Some(previous) = expected {
        ensure!(
            previous == batch.preview.snapshot,
            "預覽後資料或規則已變更，請重新預覽後再套用"
        );
    }
    // Commit children first: a failed child must not activate a recursive preset
    // at the parent and accidentally apply it on the next directory listing.
    let total = batch.writes.len();
    for (i, (dir, data, hits)) in batch.writes.into_iter().rev().enumerate() {
        if !input.paths.is_empty()
            && serde_json::to_vec(&lib.read(&dir)?)? == serde_json::to_vec(&data)?
        {
            continue;
        }
        lib.commit(&dir, data).with_context(|| {
            format!(
                "已寫入 {i} 個資料夾，{} 處理失敗，其餘 {} 個尚未執行",
                dir.display(),
                total - i - 1
            )
        })?;
        assign_groups(lib, hits).context("已寫入標籤，分組儲存失敗")?;
    }
    Ok(batch.preview)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{commands::apply_new_files, models::FileItem};
    use tempfile::tempdir;

    fn choice(root: &Path, lib: &Library) -> RuleChoice {
        RuleChoice {
            path: root.to_string_lossy().into_owned(),
            preset_ids: vec![],
            paths: vec![],
            excluded: vec![],
            files: true,
            folders: false,
            preset_id: Some(
                lib.rules
                    .types
                    .iter()
                    .find(|t| t.name == "comic")
                    .unwrap()
                    .id,
            ),
            recursive: true,
            existing: true,
            clear: false,
        }
    }
    fn file(dir: &Path, name: &str) -> FileItem {
        FileItem {
            settling: false,
            name: name.into(),
            path: dir.join(name).to_string_lossy().into_owned(),
            is_dir: false,
            file_size: Some(1),
            modified_time: None,
            modified_seconds: None,
            extension: Some("zip".into()),
        }
    }

    #[test]
    fn manual_union_deduplicates_skips_empty_and_never_binds() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let dir = tmp.path().join("books");
        fs::create_dir(&dir)?;
        let matched = dir.join("[A] Book.zip");
        let skipped = dir.join("no match.zip");
        let unchecked = dir.join("[B] ignored.zip");
        for p in [&matched, &skipped, &unchecked] {
            fs::write(p, b"x")?;
            lib.edit(p, |e| e.tags.push("keep".into()))?;
        }
        let mut input = choice(&dir, &lib);
        let mut second = lib
            .rules
            .types
            .iter()
            .find(|t| Some(t.id) == input.preset_id)
            .unwrap()
            .clone();
        second.id = 365;
        second.name = "book".into();
        let mut extra = second.tag_rules[0].clone();
        extra.pattern = "(Book)".into();
        second.tag_rules.push(extra);
        lib.rules.types.push(second);
        input.preset_ids = vec![365];
        input.clear = true;
        input.paths = vec![matched.clone(), skipped.clone(), unchecked.clone()];
        let preview = build(&lib, &input)?.preview;
        assert_eq!(preview.changes.len(), 2);
        input.excluded = vec![unchecked];
        apply(&mut lib, &input, Some(preview.snapshot))?;
        let data = lib.read(&dir)?;
        assert!(data.preset.is_none());
        assert_eq!(data.files["[A] Book.zip"].tags, ["A", "Book"]);
        assert_eq!(data.files["no match.zip"].tags, ["keep"]);
        assert_eq!(data.files["[B] ignored.zip"].tags, ["keep"]);
        Ok(())
    }

    #[test]
    fn grouped_preview_is_read_only_and_existing_matches_join_on_apply() -> Result<()> {
        use crate::commands::tag_groups::{change, GroupChange, TagFolder};
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let dir = tmp.path().join("books");
        fs::create_dir(&dir)?;
        let old = "[A] Existing.zip";
        fs::write(dir.join(old), "a")?;
        lib.edit(&dir.join(old), |e| e.tags.push("A".into()))?;
        let id = lib.tags[0].id;
        let group_id = change(
            &mut lib,
            GroupChange::Create {
                name: "作者".into(),
                parent_id: None,
            },
        )?[0]
            .id;
        let file_path = lib.root.join("tag-groups.json");
        let members =
            || -> Result<Vec<TagFolder>> { Ok(serde_json::from_slice(&fs::read(&file_path)?)?) };
        let input = choice(&dir, &lib);
        let preset = lib
            .rules
            .types
            .iter_mut()
            .find(|t| Some(t.id) == input.preset_id)
            .unwrap();
        preset.tag_rules[0].group_id = Some(group_id);
        let check = build(&lib, &input)?;
        assert!(check.preview.changes.is_empty());
        assert!(members()?[0].tag_ids.is_empty());
        apply(&mut lib, &input, Some(check.preview.snapshot))?;
        assert!(members()?[0].tag_ids.contains(&id));
        let new = "[B] New.zip";
        fs::write(dir.join(new), "b")?;
        apply_new_files(&mut lib, &dir, &[file(&dir, new)])?;
        assert_eq!(members()?[0].tag_ids.len(), 2);
        change(&mut lib, GroupChange::Delete { id: group_id })?;
        let missing = "[C] New.zip";
        fs::write(dir.join(missing), "c")?;
        apply_new_files(&mut lib, &dir, &[file(&dir, missing)])?;
        assert_eq!(lib.read(&dir)?.files[missing].tags, vec!["C"]);
        assert!(members()?.is_empty());
        Ok(())
    }

    #[test]
    fn baseline_matches_only_new_files_and_remembers_removals() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let dir = tmp.path().join("books");
        fs::create_dir(&dir)?;
        let old = "[Old] Book.zip";
        let new = "[A、B] New.zip";
        let unmatched = "Nothing.zip";
        fs::write(dir.join(old), "a")?;
        let mut input = choice(&dir, &lib);
        input.existing = false;
        apply(&mut lib, &input, None)?;
        fs::write(dir.join(new), "b")?;
        fs::write(dir.join(unmatched), "c")?;
        let files = vec![file(&dir, old), file(&dir, new), file(&dir, unmatched)];
        apply_new_files(&mut lib, &dir, &files)?;
        let data = lib.read(&dir)?;
        assert!(!data.files.contains_key(old));
        assert!(data.evaluated.contains(unmatched));
        assert_eq!(data.files[new].tags, vec!["A", "B"]);
        lib.edit(&dir.join(new), |e| e.tags.retain(|t| t != "A"))?;
        apply_new_files(&mut lib, &dir, &files)?;
        assert_eq!(lib.read(&dir)?.files[new].tags, vec!["B"]);
        Ok(())
    }

    #[test]
    fn new_descendants_keep_the_binding_from_before_parent_unbinds() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let root = tmp.path().join("books");
        let existing = root.join("existing");
        fs::create_dir_all(&existing)?;
        let mut input = choice(&root, &lib);
        input.recursive = false;
        input.existing = false;
        apply(&mut lib, &input, None)?;
        let deep = root.join("new/deep");
        fs::create_dir_all(&deep)?;
        let bound = |lib: &Library, dir: &Path| {
            super::super::folder_rule_presets::effective(lib, dir).map(|p| p.is_some())
        };
        assert!(!bound(&lib, &existing)?);
        let id = lib.register(&existing);
        super::super::items::rename(&mut lib, id, "other")?;
        assert!(!bound(&lib, &root.join("other"))?);
        fs::create_dir(&existing)?;
        assert!(bound(&lib, &existing)?);
        assert!(bound(&lib, &deep)?);
        input.preset_id = None;
        apply(&mut lib, &input, None)?;
        assert!(!bound(&lib, &root)?);
        assert!(bound(&lib, &deep)?);
        let later = root.join("later");
        fs::create_dir(&later)?;
        assert!(!bound(&lib, &later)?);
        Ok(())
    }

    #[test]
    fn explicit_recursive_action_adds_bindings_once() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let root = tmp.path().join("books");
        let file = "[A] Book.ZIP";
        for part in ["skip", "use", "own"] {
            let dir = root.join(part);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(file), "a")?;
        }
        let mut skip = choice(&root.join("skip"), &lib);
        skip.preset_id = Some(0);
        apply(&mut lib, &skip, None)?;
        let mut own = choice(&root.join("own"), &lib);
        own.existing = false;
        apply(&mut lib, &own, None)?;
        let input = choice(&root, &lib);
        let plan = apply(&mut lib, &input, None)?;
        assert_eq!(plan.files, 3);
        assert_eq!(plan.changes.len(), 3);
        for part in ["use", "own", "skip"] {
            assert_eq!(lib.read(&root.join(part))?.files[file].tags, vec!["A"]);
        }
        let child = root.join("use/new");
        fs::create_dir(&child)?;
        fs::write(child.join(file), "a")?;
        apply_new_files(&mut lib, &child, &[self::file(&child, file)])?;
        assert_eq!(lib.read(&child)?.files[file].tags, vec!["A"]);
        Ok(())
    }

    #[test]
    fn stale_preview_and_invalid_pattern_do_not_clear_manual_labels() -> Result<()> {
        let tmp = tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let dir = tmp.path().join("books");
        fs::create_dir(&dir)?;
        let name = "[A] Book.zip";
        let path = dir.join(name);
        fs::write(&path, "a")?;
        lib.edit(&path, |e| {
            e.tags.push("Manual".into());
            e.category = Some("Note".into());
            e.cover = Some("3.jpg".into())
        })?;
        let mut input = choice(&dir, &lib);
        let plan = apply(&mut lib, &input, None)?;
        assert!(plan.changes[0].removed.is_empty());
        input.clear = true;
        let review = build(&lib, &input)?.preview;
        assert_eq!(review.changes[0].removed, vec!["Manual"]);
        lib.edit(&path, |e| e.category = Some("Changed".into()))?;
        assert!(apply(&mut lib, &input, Some(review.snapshot)).is_err());
        let saved = lib.rules.types.clone();
        lib.rules
            .types
            .iter_mut()
            .find(|t| Some(t.id) == input.preset_id)
            .unwrap()
            .tag_rules[0]
            .pattern = "[".into();
        assert!(apply(&mut lib, &input, None).is_err());
        assert_eq!(lib.read(&dir)?.files[name].tags, vec!["A", "Manual"]);
        lib.rules.types = saved;
        let review = build(&lib, &input)?.preview;
        apply(&mut lib, &input, Some(review.snapshot))?;
        let data = lib.read(&dir)?;
        assert_eq!(data.files[name].tags, vec!["A"]);
        assert_eq!(data.files[name].category.as_deref(), Some("Changed"));
        assert_eq!(data.files[name].cover.as_deref(), Some("3.jpg"));
        Ok(())
    }

    #[test]
    fn turning_off_display_does_not_stop_bindings_and_unbinding_preserves_tags() -> Result<()> {
        use super::super::folder_rule_presets::effective;
        use crate::{policy::Mode, storage::Store};
        let tmp = tempdir()?;
        let store = Store::open(tmp.path().join("app"))?;
        let mut lib = store.lock()?;
        let root = tmp.path().join("books");
        let browse = root.join("browse");
        let tags = root.join("tags");
        let nested = tags.join("full");
        let normal = root.join("normal");
        let name = "[Author] book.zip";
        for dir in [&root, &browse, &tags, &nested, &normal] {
            fs::create_dir_all(dir)?;
            fs::write(dir.join(name), b"x")?;
        }
        let input = choice(&root, &lib);
        lib.policy.set(&tags, Some(Mode::Tags))?;
        lib.policy.set(&browse, Some(Mode::Browse))?;
        let preview = build(&lib, &input)?.preview;
        assert_eq!(preview.files, 5);
        assert!(!root.join(".ctp").exists());
        apply(&mut lib, &input, Some(preview.snapshot))?;
        let mut unbind = choice(&root, &lib);
        unbind.preset_id = Some(0);
        unbind.recursive = false;
        apply(&mut lib, &unbind, None)?;
        assert!(effective(&lib, &root)?.is_none());
        for dir in [&browse, &tags, &nested, &normal] {
            assert!(effective(&lib, dir)?.is_some());
            assert_eq!(lib.read(dir)?.files[name].tags, vec!["Author"]);
            let fresh = "[New] title.zip";
            fs::write(dir.join(fresh), b"x")?;
            apply_new_files(&mut lib, dir, &[file(dir, fresh)])?;
            assert_eq!(lib.read(dir)?.files[fresh].tags, vec!["New"]);
        }
        assert_eq!(lib.read(&root)?.files[name].tags, vec!["Author"]);
        Ok(())
    }
}
