use super::{
    folder_rule_presets::{active_type, enabled_for, selection},
    rules::{compile, evaluate_grouped},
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
    // null = inherit, zero = opt out, positive = explicit assignment
    pub(super) preset_id: Option<i64>,
    pub(super) recursive: bool,
    existing: bool,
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

fn is_link(meta: &fs::Metadata) -> bool {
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
    let root = Path::new(&input.path);
    ensure!(
        root.is_absolute()
            && root.is_dir()
            && !root
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".ctp")),
        "請選擇可讀取的資料夾"
    );
    let preset = selection(lib, root, input)?;
    let selected = preset
        .as_ref()
        .filter(|p| p.preset_type_id != 0)
        .map(|p| active_type(lib, p).context("找不到原先的規則集，請重新指定"))
        .transpose()?;
    let recursive = preset.as_ref().is_some_and(|p| p.apply_to_subfolders);
    let matchers = compile(selected.map_or(&[][..], |t| t.tag_rules.as_slice()))?;
    ensure!(
        !input.clear || (input.existing && !matchers.is_empty()),
        "清除標籤需要選擇有效規則，並套用至既有檔案"
    );
    let mut state = Sha256::new();
    state.update(serde_json::to_vec(&(input, &preset, selected))?);
    let mut preview = FolderPlan::default();
    let mut writes = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        // Stop here, before opening an excluded descendant's .ctp. A separately
        // managed location below this boundary owns its own rules.
        if !lib.policy.managed(&dir) {
            continue;
        }
        let mut data = lib.read(&dir)?;
        let mut hits = GroupHits::new();
        if dir != root && data.preset.is_some() {
            continue;
        }
        state.update(serde_json::to_vec(&(&dir, &data))?);
        preview.folders += 1;
        if dir == root {
            data.preset = if input.preset_id.is_some() {
                preset.clone()
            } else {
                None
            };
        }
        if let Some(t) = selected {
            let mut paths = fs::read_dir(&dir)
                .with_context(|| format!("無法讀取 {}", dir.display()))?
                .map(|e| e.map(|x| x.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            paths.sort();
            for path in paths {
                if path
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(".ctp"))
                {
                    continue;
                }
                let meta = fs::symlink_metadata(&path)
                    .with_context(|| format!("無法讀取 {}", path.display()))?;
                if is_link(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    if recursive {
                        dirs.push(path)
                    }
                    continue;
                }
                if !meta.is_file() {
                    continue;
                }
                let name = file_name(&path)?;
                if !enabled_for(&name, &t.extensions) {
                    continue;
                }
                preview.files += 1;
                state.update(serde_json::to_vec(&(&path, meta.len(), meta.modified()?))?);
                // Unchecked "apply to existing" still establishes a baseline.
                data.evaluated.insert(name.clone());
                if !input.existing {
                    continue;
                }
                let desired = evaluate_grouped(&matchers, &name, &mut hits);
                let current = data
                    .files
                    .get(&name)
                    .map(|e| e.tags.as_slice())
                    .unwrap_or_default();
                let added: Vec<_> = desired
                    .iter()
                    .filter(|tag| !current.contains(tag))
                    .cloned()
                    .collect();
                let removed: Vec<_> = current
                    .iter()
                    .filter(|tag| input.clear && !desired.contains(tag))
                    .cloned()
                    .collect();
                if added.is_empty() && removed.is_empty() {
                    continue;
                }
                let entry = data.files.entry(name).or_default();
                if entry.size.is_none() {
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
        } else {
            data.evaluated.clear();
        }
        writes.push((dir, data, hits));
    }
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
    fn override_and_disabled_subtrees_are_excluded_from_parent() -> Result<()> {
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
        assert_eq!(plan.files, 1);
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(lib.read(&root.join("use"))?.files[file].tags, vec!["A"]);
        for part in ["skip", "own"] {
            let dir = root.join(part);
            apply_new_files(&mut lib, &dir, &[self::file(&dir, file)])?;
            assert!(lib.read(&dir)?.files.is_empty());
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
            e.note = "Note".into();
            e.cover = Some("3.jpg".into())
        })?;
        let mut input = choice(&dir, &lib);
        let plan = apply(&mut lib, &input, None)?;
        assert!(plan.changes[0].removed.is_empty());
        input.clear = true;
        let review = build(&lib, &input)?.preview;
        assert_eq!(review.changes[0].removed, vec!["Manual"]);
        lib.edit(&path, |e| e.note = "Changed".into())?;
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
        assert_eq!(data.files[name].note, "Changed");
        assert_eq!(data.files[name].cover.as_deref(), Some("3.jpg"));
        Ok(())
    }

    #[test]
    fn rules_do_not_cross_browse_or_tags_only_boundaries() -> Result<()> {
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
        assert!(build(&lib, &input).is_err());
        assert!(apply(&mut lib, &input, None).is_err());
        assert!(!root.join(".ctp").exists());
        lib.policy.set(&root, Some(Mode::Full))?;
        lib.policy.set(&browse, Some(Mode::Browse))?;
        lib.policy.set(&tags, Some(Mode::Tags))?;
        lib.policy.set(&nested, Some(Mode::Full))?;
        let before = build(&lib, &input)?.preview;
        assert_eq!(before.files, 2);
        assert_eq!(before.folders, 2);
        apply(&mut lib, &input, Some(before.snapshot))?;
        assert_eq!(lib.read(&normal)?.files[name].tags, vec!["Author"]);
        for dir in [&browse, &tags, &nested] {
            assert!(effective(&lib, dir)?.is_none());
            apply_new_files(&mut lib, dir, &[file(dir, name)])?;
            assert!(!dir.join(".ctp").exists());
            assert!(crate::commands::destination_tags(&lib, &dir.join(name))?
                .0
                .is_empty());
        }
        assert!(build(&lib, &choice(&tags, &lib)).is_err());
        let nested_choice = choice(&nested, &lib);
        apply(&mut lib, &nested_choice, None)?;
        assert_eq!(lib.read(&nested)?.files[name].tags, vec!["Author"]);
        // Disabling an existing local preset must not mark files as evaluated.
        let fresh = "[New] title.zip";
        fs::write(nested.join(fresh), b"x")?;
        let path = nested.join(".ctp/metadata.json");
        let before = fs::read(&path)?;
        for mode in [Mode::Tags, Mode::Browse] {
            lib.policy.set(&nested, Some(mode))?;
            assert!(effective(&lib, &nested)?.is_none());
            apply_new_files(&mut lib, &nested, &[file(&nested, fresh)])?;
            assert_eq!(fs::read(&path)?, before);
        }
        Ok(())
    }
}
