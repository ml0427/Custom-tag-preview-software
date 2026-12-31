use super::{external, filesystem, items, scan, tags};
use crate::storage::*;
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
fn seed(root: &Path) -> Result<(Store, PathBuf, PathBuf)> {
    let store = Store::managed_fixture(root.join("app"))?;
    let dir = root.join("作品");
    fs::create_dir_all(&dir)?;
    let path = dir.join("A (完).zip");
    fs::write(&path, b"sample")?;
    Ok((store, dir, path))
}
fn label(lib: &mut Library, p: &Path, name: &str) -> Result<i64> {
    let id = lib.register(p);
    let t = tags::create(lib, name)?;
    assert_eq!(tags::batch(lib, vec![id], t.id, true)?, 1);
    Ok(t.id)
}
#[test]
fn portable_metadata_and_tag_scope_survive_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let other = d.join("B.jpg");
    fs::write(&other, b"plain")?;
    let mut l = store.lock()?;
    let listing = items::directory(&mut l, &d, filesystem::list(&d)?)?;
    assert_eq!(listing.content.len(), 2);
    assert!(!d.join(".ctp").exists());
    let id = label(&mut l, &p, "冒險")?;
    label(&mut l, &d, "收藏")?;
    l.edit(&p, |e| {
        e.category = Some("進度".into());
        e.cover = Some("a.jpg".into());
    })?;
    assert_eq!(filesystem::list(&d)?.len(), 2);
    assert!(!tmp.path().join("app/comic.db").exists());
    drop(l);
    drop(store);
    let mut l = Library::managed_fixture(tmp.path().join("app"))?;
    let result = items::query(
        &mut l,
        0,
        200,
        items::Filter {
            exclude: vec![id],
            ..Default::default()
        },
        "name",
        true,
        None,
    )?;
    assert_eq!(result.total_elements, 1);
    assert_eq!(result.content[0].name, "作品");
    let moved = tmp.path().join("新名");
    fs::rename(&d, &moved)?;
    let mut fresh = Library::managed_fixture(tmp.path().join("other"))?;
    items::directory(&mut fresh, &moved, filesystem::list(&moved)?)?;
    let e = fresh.item(&moved.join(p.file_name().unwrap()))?;
    assert_eq!(e.tags[0].name, "冒險");
    assert_eq!(e.category.as_deref(), Some("進度"));
    assert_eq!(e.cover_cache_path.as_deref(), Some("a.jpg"));
    assert_eq!(fresh.item(&moved)?.tags[0].name, "收藏");
    Ok(())
}
#[test]
fn batch_preflight_and_corruption_never_truncate_saved_data() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let mut l = store.lock()?;
    let t = tags::create(&mut l, "x")?;
    let id = l.register(&p);
    let absent = l.register(&d.join("missing"));
    assert!(tags::batch(&mut l, vec![id, absent], t.id, true).is_err());
    assert!(l.read(&d)?.files.is_empty());
    label(&mut l, &p, "x")?;
    let md = d.join(".ctp/metadata.json");
    assert!(!md.with_extension("json.bak").exists());
    fs::write(&md, b"bad")?;
    assert!(l.edit(&p, |e| e.category = Some("fail".into())).is_err());
    let page = items::directory(&mut l, &d, filesystem::list(&d)?)?;
    assert!(!page.warnings.is_empty());
    assert_eq!(page.content.len(), 1);
    assert_eq!(fs::read(&md)?, b"bad");
    fs::write(&md, br#"{"version":1,"folder":{},"files":{"../else":{}}}"#)?;
    assert!(l.read(&d).is_err());
    Ok(())
}
#[test]
fn confirmed_move_rechecks_hash_and_keeps_category_history_and_tags() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let dest = tmp.path().join("new");
    fs::create_dir(&dest)?;
    let new = dest.join("B.zip");
    {
        let mut l = store.lock()?;
        label(&mut l, &p, "test")?;
        l.edit(&p, |e| e.category = Some("ok".into()))?;
        l.history.insert(key(&p), 5);
    }
    external::fingerprint_dir(&store, &d)?;
    let mut l = store.lock()?;
    fs::copy(&p, &new)?;
    assert!(
        items::directory(&mut l, &dest, filesystem::list(&dest)?)?.content[0]
            .originals
            .is_empty()
    );
    fs::remove_file(&p)?;
    let page = items::directory(&mut l, &dest, filesystem::list(&dest)?)?;
    let original = &page.content[0].originals[0];
    assert!(original.verified);
    fs::write(&new, b"foobar")?;
    assert!(external::confirm(&mut l, original.id, &new).is_err());
    assert_eq!(l.read(&d)?.files.len(), 1);
    fs::write(&new, b"sample")?;
    external::confirm(&mut l, original.id, &new)?;
    let item = l.item(&new)?;
    assert_eq!(item.tags[0].name, "test");
    assert_eq!(item.category.as_deref(), Some("ok"));
    assert_eq!(item.open_count, 5);
    assert!(l.read(&d)?.files.is_empty());
    Ok(())
}
#[test]
fn rebuild_skips_thumbnails_and_preserves_concurrent_edits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    {
        let mut l = store.lock()?;
        label(&mut l, &p, "one")?;
    }
    let nested = d.join(".ctp/thumbnails/other/.ctp");
    fs::create_dir_all(&nested)?;
    fs::write(nested.join("metadata.json"), b"bad")?;
    let scope = vec![d.to_string_lossy().to_string()];
    let cancelled = scan::rebuild(&store, scope.clone(), true, |_| {
        store.cancel.store(true, Ordering::Release)
    })?;
    assert!(cancelled.cancelled);
    assert_eq!(store.lock()?.rows.len(), 1);
    let out = scan::rebuild(&store, scope.clone(), true, |_| {
        let mut l = store.lock().unwrap();
        l.edit(&p, |e| e.category = Some("edited".into())).unwrap();
    })?;
    assert_eq!(out.folders, 1);
    assert!(out.errors.is_empty());
    assert_eq!(
        store.lock()?.rows[&key(&p)].entry.category.as_deref(),
        Some("edited")
    );
    drop(store);
    fs::write(tmp.path().join("app/search.index"), b"bad")?;
    let recovered = Store::managed_fixture(tmp.path().join("app"))?;
    assert_eq!(recovered.lock()?.status, "damaged");
    scan::rebuild(&recovered, scope, true, |_| {})?;
    assert_eq!(recovered.lock()?.status, "ok");
    assert_eq!(recovered.lock()?.rows.len(), 1);
    Ok(())
}
#[test]
fn search_groups_focus_paging_and_rename() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let mut l = store.lock()?;
    let a = label(&mut l, &p, "one")?;
    let b = label(&mut l, &p, "two")?;
    let second = d.join("B.zip");
    fs::write(&second, b"other")?;
    label(&mut l, &second, "one")?;
    let filter = items::Filter {
        all: vec![a],
        any: vec![b],
        ..Default::default()
    };
    assert_eq!(
        items::query(&mut l, 0, 1, filter, "name", true, None)?.total_elements,
        1
    );
    let focus = l.register(&second);
    assert_eq!(
        items::query(&mut l, 0, 1, Default::default(), "name", true, Some(focus))?.number,
        1
    );
    for (q, n) in [("zip", 0), (".zip", 2), ("two", 1)] {
        let f = items::Filter {
            search: q.into(),
            ..Default::default()
        };
        assert_eq!(
            items::query(&mut l, 0, 200, f, "name", true, None)?.total_elements,
            n
        );
    }
    tags::rewrite(&mut l, a, Some("changed"), false)?;
    assert!(l.tags.iter().any(|t| t.id == a && t.name == "changed"));
    assert!(items::rename(&mut l, focus, "../bad").is_err());
    let renamed = items::rename(&mut l, focus, "C")?;
    assert_eq!(renamed.name, "C.zip");
    assert_eq!(renamed.tags[0].id, a);
    Ok(())
}
#[test]
fn offline_global_rename_reports_partial_success() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let mut l = store.lock()?;
    let a = label(&mut l, &p, "one")?;
    let other = tmp.path().join("other");
    fs::create_dir(&other)?;
    label(&mut l, &other, "one")?;
    fs::rename(&other, tmp.path().join("off"))?;
    assert!(tags::rewrite(&mut l, a, Some("new"), false).is_err());
    assert_eq!(l.read(&d)?.files["A (完).zip"].tags, vec!["new"]);
    assert_eq!(l.read(&tmp.path().join("off"))?.folder.tags, vec!["one"]);
    Ok(())
}

#[test]
fn partial_rebuild_cannot_claim_unscanned_drives_are_current() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    {
        let mut lib = store.lock()?;
        label(&mut lib, &p, "keep")?;
        lib.status = "damaged";
    }
    let scope = vec![d.to_string_lossy().to_string()];
    scan::rebuild(&store, scope.clone(), false, |_| {})?;
    assert_eq!(store.lock()?.status, "partial");
    let restart = Store::managed_fixture(tmp.path().join("app"))?;
    assert_eq!(restart.lock()?.status, "partial");
    scan::rebuild(&restart, scope, true, |_| {})?;
    assert_eq!(restart.lock()?.status, "ok");
    Ok(())
}
#[test]
fn ten_thousand_entry_search_and_directory() -> Result<()> {
    use crate::models::FileItem;
    use std::time::Instant;
    let tmp = tempfile::tempdir()?;
    let (store, d, _) = seed(tmp.path())?;
    let mut l = store.lock()?;
    let mut data = Metadata::default();
    let files: Vec<FileItem> = (0..10000)
        .map(|n| {
            let name = format!("f{n}.jpg");
            if n % 2 == 0 {
                data.files.insert(
                    name.clone(),
                    Entry {
                        size: Some(101),
                        mtime: Some(123),
                        tags: vec!["test".into()],
                        ..Default::default()
                    },
                );
            }
            FileItem {
                settling: false,
                path: d.join(&name).to_string_lossy().into(),
                name,
                is_dir: false,
                file_size: Some(if n % 2 == 0 { 101 } else { 100 }),
                modified_seconds: Some(123),
                modified_time: None,
                extension: Some("jpg".into()),
            }
        })
        .collect();
    l.commit(&d, data)?;
    l.flush()?;
    let id = l.tags[0].id;
    for _ in 0..3 {
        let files = files.clone();
        let start = Instant::now();
        let page = items::directory(&mut l, &d, files)?;
        println!("10k metadata: {:?}", start.elapsed());
        assert_eq!(page.content.len(), 10000);
        let start = Instant::now();
        let q = items::query(
            &mut l,
            0,
            200,
            items::Filter {
                all: vec![id],
                ..Default::default()
            },
            "name",
            true,
            None,
        )?;
        println!("5k tag query: {:?}", start.elapsed());
        assert_eq!((q.total_elements, q.content.len()), (5000, 200));
    }
    Ok(())
}

#[test]
fn editing_parent_during_scan_still_discovers_children() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let child = d.join("子目錄");
    fs::create_dir(&child)?;
    let mut incoming = Metadata::default();
    incoming.folder.tags.push("new".into());
    atomic_json(&ensure_ctp(&child)?.join("metadata.json"), &incoming)?;
    scan::rebuild(&store, vec![d.to_string_lossy().into_owned()], true, |_| {
        let mut l = store.lock().unwrap();
        l.edit(&p, |e| e.category = Some("edit".into())).unwrap();
    })?;
    let l = store.lock()?;
    assert_eq!(l.rows[&key(&p)].entry.category.as_deref(), Some("edit"));
    assert_eq!(l.rows[&key(&child)].entry.tags, ["new"]);
    Ok(())
}

#[test]
fn unrelated_metadata_never_gets_replaced() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let target = ensure_ctp(&d)?.join("metadata.json");
    let data = br#"{"version":1,"anything":true}"#;
    fs::write(&target, data)?;
    assert!(store
        .lock()?
        .edit(&p, |e| e.category = Some("fail".into()))
        .is_err());
    assert_eq!(fs::read(target)?, data);
    Ok(())
}

#[cfg(windows)]
#[test]
fn locked_metadata_is_readable_and_failed_replace_keeps_original() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir()?;
    let (store, d, p) = seed(tmp.path())?;
    let mut l = store.lock()?;
    label(&mut l, &p, "keep")?;
    let target = d.join(".ctp/metadata.json");
    let before = fs::read(&target)?;
    let guard = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&target)?;
    assert_eq!(l.item(&p)?.tags[0].name, "keep");
    assert!(l.edit(&p, |e| e.tags.clear()).is_err());
    assert_eq!(fs::read(&target)?, before);
    assert_eq!(l.rows[&key(&p)].entry.tags, ["keep"]);
    drop(guard);
    l.edit(&p, |e| e.tags.clear())?;
    assert!(l.item(&p)?.tags.is_empty());
    Ok(())
}

#[test]
fn legacy_note_is_discarded_without_losing_labels() -> Result<()> {
    let record: crate::storage::Entry =
        serde_json::from_str(r#"{"note":"legacy","tags":["keep"]}"#)?;
    assert_eq!(record.tags, vec!["keep"]);
    assert!(serde_json::to_value(record)?.get("note").is_none());
    Ok(())
}
