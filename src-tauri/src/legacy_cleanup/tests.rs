use super::*;
use tempfile::{tempdir, TempDir};

const DB: &[u8] = b"SQLite format 3\0legacy records";
fn fixture() -> (TempDir, Cleanup) {
    let tmp = tempdir().unwrap();
    let app = Cleanup::new(tmp.path().join("Roaming"), tmp.path().join("Local"));
    fs::create_dir_all(app.roaming.join("thumb_cache")).unwrap();
    fs::create_dir(&app.local).unwrap();
    (tmp, app)
}
fn legacy(app: &Cleanup) {
    fs::write(app.roaming.join("comic.db"), DB).unwrap();
    fs::write(app.roaming.join("thumb_cache/42.jpg"), b"jpeg").unwrap();
    fs::write(app.roaming.join("thumb_cache/42.version.json"), b"{}").unwrap();
}

#[test]
fn no_prompt_until_legacy_files_exist_and_keep_is_permanent() {
    let (_tmp, app) = fixture();
    assert!(app.status().unwrap().is_none());
    legacy(&app);
    assert!(app.decide(true).is_err());
    let info = app.status().unwrap().unwrap();
    assert_eq!((info.database, info.thumbnails, info.icons), (1, 2, 0));
    assert!(!info.migration_detected);
    assert_eq!(info.bytes, DB.len() as u64 + 6);
    app.decide(false).unwrap();
    assert!(app.decide(true).is_err());
    assert!(app.roaming.join("thumb_cache/42.jpg").exists());
    assert_eq!(fs::read(app.roaming.join("comic.db")).unwrap(), DB);
    assert!(!app.roaming.join("backups").exists());
    let restarted = Cleanup::new(app.roaming, app.local);
    assert!(restarted.status().unwrap().is_none());
}

fn simulate_recycle(tmp: &TempDir, items: &[Item]) -> Result<()> {
    for item in items {
        fs::rename(&item.path, tmp.path().join(item.path.file_name().unwrap()))?;
    }
    Ok(())
}

#[test]
fn only_old_data_is_recycled_and_previous_backups_are_untouched() {
    let (_tmp, app) = fixture();
    legacy(&app);
    fs::create_dir(app.roaming.join("backups")).unwrap();
    fs::create_dir(app.roaming.join(".ctp")).unwrap();
    let keep = [
        "backups/old.zip",
        "thumb_cache/0.jpg",
        "thumb_cache/private.jpg",
        "thumb_cache/42.json",
        "tags.json",
        "rules.json",
        "folder-modes.json",
        "history.json",
        "search.index",
        ".ctp/metadata.json",
    ];
    for name in keep {
        fs::write(app.roaming.join(name), b"keep").unwrap();
    }
    fs::write(app.roaming.join("legacy-tags.json"), br#"{"1":"test"}"#).unwrap();
    fs::write(app.local.join("ctp-0.153.0.ico"), b"custom artwork").unwrap();
    let info = app.status().unwrap().unwrap();
    assert!(info.migration_detected);
    assert_eq!(info.icons, 0);
    app.decide_with(true, |items| simulate_recycle(&_tmp, items))
        .unwrap();
    assert_eq!(
        fs::read_dir(app.roaming.join("backups")).unwrap().count(),
        1
    );
    for (path, data) in [
        ("comic.db", DB),
        ("thumb_cache/42.jpg", b"jpeg"),
        ("thumb_cache/42.version.json", b"{}"),
    ] {
        assert_eq!(
            fs::read(_tmp.path().join(Path::new(path).file_name().unwrap())).unwrap(),
            data
        );
        assert!(!app.roaming.join(path).exists());
    }
    for name in keep {
        assert_eq!(fs::read(app.roaming.join(name)).unwrap(), b"keep");
    }
    assert!(app.local.join("ctp-0.153.0.ico").is_file());
    assert!(app.migrated());
    legacy(&app);
    assert!(Cleanup::new(app.roaming, app.local)
        .status()
        .unwrap()
        .is_none());
}

#[test]
fn failed_recycling_preserves_database_and_retries_only_pending_items() {
    let (tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    assert!(app.decide_with(true, |_| Ok(())).is_err());
    assert_eq!(app.inventory().unwrap().len(), 3);
    assert!(app
        .decide_with(true, |batch| {
            assert_eq!(batch.len(), 2);
            simulate_recycle(&tmp, &batch[..1])?;
            anyhow::bail!("cancelled")
        })
        .is_err());
    assert_eq!(app.inventory().unwrap().len(), 2);
    assert_eq!(fs::read(app.roaming.join("comic.db")).unwrap(), DB);
    assert!(!app.roaming.join(MARKER).exists());
    assert!(!app.roaming.join("backups").exists());
    app.decide_with(true, |items| simulate_recycle(&tmp, items))
        .unwrap();
    assert!(app.inventory().unwrap().is_empty());
    assert!(app.roaming.join("thumb_cache").is_dir());
    assert!(app.roaming.join(MARKER).is_file());
}

#[test]
fn changes_during_recycling_prevent_database_removal() {
    let (tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    assert!(app
        .decide_with(true, |items| {
            simulate_recycle(&tmp, items)?;
            fs::write(app.roaming.join("comic.db-wal"), b"pending")?;
            Ok(())
        })
        .is_err());
    assert_eq!(fs::read(app.roaming.join("comic.db")).unwrap(), DB);
    assert!(!app.roaming.join(MARKER).exists());
}

#[test]
fn changed_inventory_and_sqlite_sidecars_block_cleanup() {
    let (_tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    for suffix in ["-journal", "-shm", "-wal"] {
        let journal = app.roaming.join(format!("comic.db{suffix}"));
        fs::write(&journal, b"pending").unwrap();
        assert!(app.decide(true).is_err());
        assert_eq!(fs::read(&journal).unwrap(), b"pending");
        fs::remove_file(&journal).unwrap();
    }
    fs::write(app.roaming.join("thumb_cache/123.jpg"), b"new").unwrap();
    assert!(app.decide(true).is_err());
    assert_eq!(app.inventory().unwrap().len(), 4);
    assert!(!app.roaming.join("backups").exists());
}

#[test]
fn invalid_database_is_preserved() {
    let (_tmp, app) = fixture();
    fs::write(app.roaming.join("comic.db"), b"not sqlite").unwrap();
    app.status().unwrap().unwrap();
    assert!(app.decide(true).is_err());
    assert!(app.roaming.join("comic.db").exists());
    assert!(app.decide(false).is_ok());
}

#[cfg(windows)]
#[test]
fn open_database_writer_blocks_cleanup() {
    let (_tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    let writer = File::options()
        .write(true)
        .open(app.roaming.join("comic.db"))
        .unwrap();
    assert!(app.decide(true).is_err());
    assert_eq!(app.inventory().unwrap().len(), 3);
    drop(writer);
    app.decide_with(true, |items| simulate_recycle(&_tmp, items))
        .unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "Uses the Windows Recycle Bin for temporary test files"]
fn real_recycle_and_restore() {
    let (_tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    let result = app.decide(true);
    let mut recycled = trash::os_limited::list()
        .unwrap()
        .into_iter()
        .filter(|i| i.original_parent.starts_with(&app.roaming))
        .collect::<Vec<_>>();
    let count = recycled.len();
    for item in &mut recycled {
        let name = match item.name.as_str() {
            "comic" | "comic.db" => "comic.db",
            "42" | "42.jpg" => "42.jpg",
            "42.version" | "42.version.json" => "42.version.json",
            _ => panic!("unexpected file in isolated recycle test"),
        };
        item.name = name.to_owned();
    }
    if count > 0 {
        trash::os_limited::restore_all(recycled).unwrap();
    }
    result.unwrap();
    assert_eq!(count, 3);
    assert_eq!(fs::read(app.roaming.join("comic.db")).unwrap(), DB);
    assert_eq!(
        fs::read(app.roaming.join("thumb_cache/42.jpg")).unwrap(),
        b"jpeg"
    );
    assert_eq!(
        fs::read(app.roaming.join("thumb_cache/42.version.json")).unwrap(),
        b"{}"
    );
    assert!(!app.roaming.join("backups").exists());
}
