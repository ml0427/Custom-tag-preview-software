use super::*;
use crate::{
    policy::Mode,
    storage::{read_metadata, Metadata},
};
use tempfile::TempDir;

#[test]
fn cross_volume_merge_stashes_outside_source_and_cleans_up_on_exit() -> Result<()> {
    let (tmp, store, src, dest) = setup()?;
    let target = dest.join(src.file_name().unwrap());
    fs::create_dir(&target)?;
    let data = src.join("data");
    fs::write(&data, b"new")?;
    fs::write(target.join("data"), b"old")?;
    fs::write(target.join("other"), b"preserved")?;
    mark(&store, &data, "new", 1)?;
    let mut job = Job::new(&store, None, "cross".into(), "replace".into());
    job.force_cross_volume = true;
    let result = job.run(vec![src.display().to_string()], &dest, "move")?;
    assert!(
        result.failed.is_empty(),
        "{}",
        result.failed.first().map_or("", |e| e.error.as_str())
    );
    assert!(!src.exists());
    assert_eq!(fs::read(target.join("data"))?, b"new");
    assert_eq!(fs::read(target.join("other"))?, b"preserved");
    undo::perform(&store, false)?;
    assert_eq!(fs::read(target.join("data"))?, b"old");
    assert_eq!(fs::read(&data)?, b"new");
    undo::perform(&store, true)?;
    assert!(!src.exists());
    undo::clear_undo(&store);
    assert!(!walkdir::WalkDir::new(tmp.path())
        .into_iter()
        .any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().starts_with(".ctp-tmp-"))));
    assert_eq!(fs::read(target.join("data"))?, b"new");
    Ok(())
}

#[test]
fn cross_volume_move_keeps_source_when_published_tree_is_changed() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    fs::write(src.join("data"), b"new")?;
    let mut job = Job::new(&store, None, "cross".into(), "skip".into());
    job.force_cross_volume = true;
    job.simulate_external_edit = true;
    let result = job.run(vec![src.display().to_string()], &dest, "move")?;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(fs::read(src.join("data"))?, b"new");
    assert_eq!(
        fs::read(dest.join(src.file_name().unwrap()).join("data"))?,
        b"externally changed"
    );
    Ok(())
}

#[test]
fn renamed_image_reuses_jpeg_cache_and_reverses_history() -> Result<()> {
    let (_tmp, store, src, _) = setup()?;
    let old = src.join("original.png");
    let new = src.join("renamed.png");
    image::DynamicImage::new_rgb8(64, 32).save(&old)?;
    mark(&store, &old, "picture", 4)?;
    crate::thumbnail_cache::get_or_create(&old, Some("cover.jpg"), || Ok(fs::read(&old)?))?;
    let id = store.lock()?.register(&old);
    store
        .run(|lib| super::super::items::rename(lib, id, "renamed.png"))
        .map_err(anyhow::Error::msg)?;
    crate::thumbnail_cache::get_or_create(&new, Some("cover.jpg"), || panic!("cache miss"))?;
    assert_eq!(store.lock()?.history[&key(&new)], 4);
    undo::perform(&store, false)?;
    assert!(old.exists() && !new.exists());
    assert_eq!(store.lock()?.history[&key(&old)], 4);
    undo::perform(&store, true)?;
    assert!(new.exists() && !old.exists());
    Ok(())
}

#[test]
fn move_between_folders_applies_destination_rule_after_preserving_tags() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    let old = src.join("[冒險]本.zip");
    let new = dest.join(old.file_name().unwrap());
    fs::write(&old, b"content")?;
    mark(&store, &old, "閱讀", 3)?;
    {
        let mut lib = store.lock()?;
        let t = lib.rules.types.iter().find(|t| t.name == "comic").unwrap();
        let mut data = Metadata::default();
        data.preset = Some(crate::models::FolderRulePreset {
            folder_item_id: 0,
            preset_type_id: t.id,
            preset_name: t.name.clone(),
            preset_display_name: t.display_name.clone(),
            preset_icon: t.icon.clone(),
            apply_to_subfolders: false,
            apply_to_files: true,
            file_extensions: t.extensions.clone(),
        });
        lib.commit(&dest, data)?;
    }
    assert_eq!(
        run(&store, &[&old], &dest, "auto", "skip")?.completed.len(),
        1
    );
    assert!(new.exists() && !old.exists());
    drop(store.settled()?);
    assert_eq!(
        read_metadata(&dest)?.files["[冒險]本.zip"].tags,
        vec!["冒險", "閱讀"]
    );
    undo::perform(&store, false)?;
    assert_eq!(
        read_metadata(&src)?.files["[冒險]本.zip"].tags,
        vec!["閱讀"]
    );
    Ok(())
}

fn setup() -> Result<(TempDir, Store, PathBuf, PathBuf)> {
    let base = tempfile::tempdir()?;
    let store = Store::managed_fixture(base.path().join("app"))?;
    let src = base.path().join("原本");
    let dest = base.path().join("目標");
    fs::create_dir(&src)?;
    fs::create_dir(&dest)?;
    Ok((base, store, src, dest))
}

fn browsing() -> Result<(TempDir, Store, PathBuf, PathBuf)> {
    let base = tempfile::tempdir()?;
    let store = Store::open(base.path().join("app"))?;
    let src = base.path().join("src");
    let dest = base.path().join("dest");
    fs::create_dir(&src)?;
    fs::create_dir(&dest)?;
    Ok((base, store, src, dest))
}

#[test]
fn browse_allows_plain_rename_replace_move_and_undo_without_metadata() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    let file = src.join("a.txt");
    fs::write(&file, b"new")?;
    fs::write(dest.join("b.txt"), b"old")?;
    let id = store.lock()?.register(&file);
    store
        .run(|lib| super::super::items::rename(lib, id, "b.txt"))
        .map_err(anyhow::Error::msg)?;
    let report = run(&store, &[&src.join("b.txt")], &dest, "move", "replace")?;
    assert_eq!(report.completed.len(), 1);
    assert_eq!(fs::read(dest.join("b.txt"))?, b"new");
    undo::perform(&store, false)?;
    undo::perform(&store, false)?;
    assert_eq!(fs::read(&file)?, b"new");
    assert_eq!(fs::read(dest.join("b.txt"))?, b"old");
    assert!(!src.join(".ctp").exists() && !dest.join(".ctp").exists());
    Ok(())
}

#[test]
fn browse_prevents_metadata_loss_before_publish_or_recycle() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    let file = src.join("labeled");
    let target = dest.join("labeled");
    fs::write(&file, b"new")?;
    fs::write(&target, b"old")?;
    store.lock()?.policy.set(&src, Some(Mode::Full))?;
    mark(&store, &file, "keep", 4)?;
    for action in ["move", "copy"] {
        assert_eq!(
            run(&store, &[&file], &dest, action, "replace")?
                .failed
                .len(),
            1
        );
        assert_eq!(run(&store, &[&src], &dest, action, "skip")?.failed.len(), 1);
    }
    assert!(!dest.join(".ctp").exists() && !dest.join("src").exists());
    store.lock()?.policy.set(&src, None)?;
    let id = store.lock()?.register(&file);
    assert!(store
        .run(|lib| super::super::items::rename(lib, id, "other"))
        .is_err());
    let doc = read_metadata(&src)?;
    assert!(check_file_removal(&*store.lock()?, &file, &doc).is_err());
    assert_eq!(doc.files["labeled"].note, "keep");
    assert_eq!(fs::read(&file)?, b"new");
    assert_eq!(fs::read(&target)?, b"old");
    assert_eq!(
        run(&store, &[&target], &src, "copy", "replace")?
            .failed
            .len(),
        1
    );
    assert_eq!(fs::read(&file)?, b"new");
    Ok(())
}

#[test]
fn changing_policy_blocks_undo_and_redo_without_losing_history() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    let file = src.join("labeled");
    let target = dest.join("labeled");
    fs::write(&file, b"new")?;
    store.lock()?.policy.set(&src, Some(Mode::Full))?;
    store.lock()?.policy.set(&dest, Some(Mode::Tags))?;
    mark(&store, &file, "keep", 4)?;
    assert_eq!(
        run(&store, &[&file], &dest, "move", "skip")?
            .completed
            .len(),
        1
    );
    store.wait_for_writer()?.policy.set(&src, None)?;
    assert!(undo::perform(&store, false).is_err());
    assert!(target.exists() && !file.exists());
    assert_eq!(read_metadata(&dest)?.files["labeled"].note, "keep");
    store.lock()?.policy.set(&src, Some(Mode::Tags))?;
    undo::perform(&store, false)?;
    store.lock()?.policy.set(&dest, None)?;
    assert!(undo::perform(&store, true).is_err());
    assert!(file.exists() && !target.exists());
    assert_eq!(read_metadata(&src)?.files["labeled"].note, "keep");
    store.lock()?.policy.set(&dest, Some(Mode::Full))?;
    undo::perform(&store, true)?;
    assert!(target.exists() && !file.exists());
    Ok(())
}

#[test]
fn tags_only_preserves_labels_and_unknown_files_but_excludes_jpeg_cache() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    store.lock()?.policy.set(&src, Some(Mode::Full))?;
    store.lock()?.policy.set(&dest, Some(Mode::Tags))?;
    let image = src.join("image.png");
    image::DynamicImage::new_rgb8(8, 8).save(&image)?;
    mark(&store, &image, "picture", 1)?;
    crate::thumbnail_cache::get_or_create(&image, Some("cover.jpg"), || Ok(fs::read(&image)?))?;
    fs::write(src.join(".ctp/extra"), b"preserve")?;
    assert_eq!(
        run(&store, &[&src], &dest, "move", "skip")?.completed.len(),
        1
    );
    let output = dest.join("src");
    assert!(!src.exists() && !output.join(".ctp/thumbnails").exists());
    assert_eq!(fs::read(output.join(".ctp/extra"))?, b"preserve");
    assert_eq!(read_metadata(&output)?.files["image.png"].note, "picture");
    store.lock()?.policy.set(&dest, None)?;
    assert!(undo::perform(&store, false).is_err());
    assert!(output.exists() && !src.exists());
    store.lock()?.policy.set(&dest, Some(Mode::Tags))?;
    undo::perform(&store, false)?;
    assert!(src.join(".ctp/thumbnails").exists());
    Ok(())
}

#[test]
fn single_cached_but_untagged_file_can_leave_managed_folder() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    store.lock()?.policy.set(&src, Some(Mode::Full))?;
    let image = src.join("image.png");
    image::DynamicImage::new_rgb8(8, 8).save(&image)?;
    crate::thumbnail_cache::get_or_create(&image, None, || Ok(fs::read(&image)?))?;
    assert_eq!(
        run(&store, &[&image], &dest, "move", "skip")?
            .completed
            .len(),
        1
    );
    assert!(dest.join("image.png").exists() && !dest.join(".ctp").exists());
    Ok(())
}

#[test]
fn tags_only_suppresses_existing_auto_rules() -> Result<()> {
    let (_base, store, src, dest) = browsing()?;
    let file = src.join("[標籤]漫畫.zip");
    fs::write(&file, b"data")?;
    {
        let mut lib = store.lock()?;
        lib.policy.set(&dest, Some(Mode::Full))?;
        let kind = lib.rules.types.iter().find(|k| k.name == "comic").unwrap();
        let doc = Metadata {
            preset: Some(crate::models::FolderRulePreset {
                folder_item_id: 0,
                preset_type_id: kind.id,
                preset_name: kind.name.clone(),
                preset_display_name: kind.display_name.clone(),
                preset_icon: kind.icon.clone(),
                apply_to_subfolders: false,
                apply_to_files: true,
                file_extensions: kind.extensions.clone(),
            }),
            ..Default::default()
        };
        lib.commit(&dest, doc)?;
        lib.policy.set(&dest, Some(Mode::Tags))?;
    }
    let path = dest.join(".ctp/metadata.json");
    let before = fs::read(&path)?;
    assert_eq!(
        run(&store, &[&file], &dest, "copy", "skip")?
            .completed
            .len(),
        1
    );
    assert_eq!(fs::read(&path)?, before);
    assert!(read_metadata(&dest)?.files.is_empty());
    Ok(())
}

#[test]
fn merge_does_not_discard_unknown_ctp_files() -> Result<()> {
    let (_base, store, src, dest) = setup()?;
    let target = dest.join(src.file_name().unwrap());
    fs::create_dir(&target)?;
    fs::create_dir(src.join(".ctp"))?;
    fs::write(src.join(".ctp/cover"), b"custom")?;
    fs::write(src.join("one"), b"data")?;
    let result = run(&store, &[&src], &dest, "move", "replace")?;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(fs::read(src.join(".ctp/cover"))?, b"custom");
    assert!(src.join("one").exists() && !target.join("one").exists());
    Ok(())
}
fn run(
    store: &Store,
    inputs: &[&Path],
    dest: &Path,
    action: &str,
    conflict: &str,
) -> Result<TransferReport> {
    Job::new(store, None, "test".into(), conflict.into()).run(
        inputs.iter().map(|p| p.display().to_string()).collect(),
        dest,
        action,
    )
}
fn mark(store: &Store, path: &Path, tag: &str, count: i64) -> Result<()> {
    let mut lib = store.lock()?;
    lib.edit(path, |entry| {
        entry.tags = vec![tag.into()];
        entry.note = tag.into();
        entry.cover = Some("cover.jpg".into());
    })?;
    lib.history.insert(key(path), count);
    lib.save_history()
}
#[test]
fn transfer_keeps_both_and_undo_redo_the_entire_batch() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    let a = src.join("A.zip");
    let b = src.join("B.zip");
    let old = dest.join("A.zip");
    for path in [&a, &b] {
        fs::write(path, b"new")?;
        mark(&store, path, "new", 7)?;
    }
    fs::write(&old, b"old")?;
    mark(&store, &old, "old", 1)?;
    let report = run(&store, &[&a, &b], &dest, "copy", "keepBoth")?;
    assert_eq!(report.completed.len(), 2);
    let copy = dest.join("A (2).zip");
    assert_eq!(
        read_metadata(&dest)?.files["A (2).zip"].cover.as_deref(),
        Some("cover.jpg")
    );
    assert_eq!(store.lock()?.history[&key(&copy)], 7);
    undo::perform(&store, false)?;
    assert!(!copy.exists() && !dest.join("B.zip").exists() && a.exists() && b.exists());
    assert_eq!(fs::read(&old)?, b"old");
    undo::perform(&store, true)?;
    assert_eq!(fs::read(&copy)?, b"new");
    assert_eq!(store.lock()?.history[&key(&old)], 1);
    assert_eq!(store.lock()?.history[&key(&copy)], 7);
    Ok(())
}
#[test]
fn move_replace_preserves_originals_can_skip_and_guards_external_changes() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    let a = src.join("A.zip");
    let b = dest.join("A.zip");
    fs::write(&a, b"new")?;
    mark(&store, &a, "new", 3)?;
    fs::write(&b, b"old")?;
    mark(&store, &b, "old", 6)?;
    assert_eq!(run(&store, &[&a], &dest, "move", "skip")?.skipped.len(), 1);
    assert_eq!(
        run(&store, &[&a], &dest, "move", "replace")?
            .completed
            .len(),
        1
    );
    assert!(!a.exists());
    assert_eq!(read_metadata(&dest)?.files["A.zip"].note, "new");
    assert_eq!(store.lock()?.history[&key(&b)], 3);
    undo::perform(&store, false)?;
    assert_eq!(fs::read(&a)?, b"new");
    assert_eq!(fs::read(&b)?, b"old");
    assert_eq!(read_metadata(&dest)?.files["A.zip"].note, "old");
    assert_eq!(store.lock()?.history[&key(&b)], 6);
    undo::perform(&store, true)?;
    fs::write(&b, b"changed after transfer")?;
    assert!(undo::perform(&store, false).is_err());
    assert_eq!(fs::read(&b)?, b"changed after transfer");
    assert!(!a.exists());
    Ok(())
}
#[test]
fn directory_copy_preserves_metadata_and_prevents_recursive_copy() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    mark(&store, &src, "資料夾", 5)?;
    let item = src.join("檔案.zip");
    fs::write(&item, b"test")?;
    mark(&store, &item, "檔案", 2)?;
    let child = src.join("child");
    fs::create_dir(&child)?;
    assert_eq!(
        run(&store, &[&src], &child, "copy", "keepBoth")?
            .failed
            .len(),
        1
    );
    assert_eq!(
        run(&store, &[&src], &dest, "copy", "keepBoth")?
            .completed
            .len(),
        1
    );
    let copy = dest.join("原本");
    let metadata = read_metadata(&copy)?;
    assert_eq!(metadata.folder.note, "資料夾");
    assert_eq!(metadata.files["檔案.zip"].note, "檔案");
    assert_eq!(store.lock()?.history[&key(&copy.join("檔案.zip"))], 2);
    undo::perform(&store, false)?;
    assert!(!copy.exists() && src.exists());
    undo::perform(&store, true)?;
    assert!(copy.is_dir());
    Ok(())
}
#[test]
fn failed_metadata_commit_does_not_lose_source_or_replace_old_file() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    let a = src.join("A.zip");
    let b = dest.join("A.zip");
    fs::write(&a, b"new")?;
    mark(&store, &a, "new", 3)?;
    fs::write(&b, b"old")?;
    fs::write(dest.join(".ctp"), b"unrelated")?;
    let report = run(&store, &[&a], &dest, "move", "replace")?;
    assert_eq!(report.failed.len(), 1);
    assert_eq!(fs::read(&a)?, b"new");
    assert_eq!(fs::read(&b)?, b"old");
    assert_eq!(fs::read(dest.join(".ctp"))?, b"unrelated");
    Ok(())
}
#[test]
fn cancel_during_copy_removes_staging_and_keeps_first_result() -> Result<()> {
    let (_tmp, store, src, dest) = setup()?;
    let a = src.join("first");
    let b = src.join("second");
    fs::write(&a, b"first")?;
    fs::write(&b, vec![7; 1024 * 1024])?;
    let mut job = Job::new(&store, None, "cancel".into(), "skip".into());
    job.cancel_after = Some(512 * 1024);
    let report = job.run(
        vec![a.display().to_string(), b.display().to_string()],
        &dest,
        "copy",
    )?;
    assert!(report.cancelled);
    assert_eq!(report.completed.len(), 1);
    assert_eq!(report.pending.len(), 1);
    assert!(a.exists() && b.exists());
    assert_eq!(fs::read_dir(&dest)?.count(), 1);
    undo::perform(&store, false)?;
    assert!(!dest.join("first").exists());
    Ok(())
}

#[test]
fn undo_json_rule_group_and_history_are_shared_and_limited_to_50() -> Result<()> {
    let (tmp, store, src, _) = setup()?;
    let a = src.join("a");
    fs::write(&a, b"contents")?;
    let groups = tmp.path().join("app/tag-groups.json");
    for i in 1..=51 {
        store
            .run(|lib| {
                storage::atomic_json(&groups, &vec![i])?;
                lib.edit(&a, |entry| entry.note = format!("{i}"))
            })
            .map_err(anyhow::Error::msg)?;
    }
    for _ in 0..50 {
        undo::perform(&store, false)?;
    }
    assert!(undo::perform(&store, false).is_err());
    assert_eq!(read_metadata(&src)?.files["a"].note, "1");
    assert_eq!(storage::load_json::<Vec<i32>>(&groups)?, Some(vec![1]));
    let mut external = Metadata::default();
    external.folder.note = "other editor".into();
    storage::atomic_json(&src.join(".ctp/metadata.json"), &external)?;
    assert!(undo::perform(&store, true).is_err());
    assert_eq!(read_metadata(&src)?.folder.note, "other editor");
    Ok(())
}
