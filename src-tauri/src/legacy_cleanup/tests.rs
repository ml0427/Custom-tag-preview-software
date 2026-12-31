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
    assert!(app.decide(false).unwrap().is_none());
    assert!(app.decide(true).is_err());
    assert!(app.roaming.join("thumb_cache/42.jpg").exists());
    assert_eq!(fs::read(app.roaming.join("comic.db")).unwrap(), DB);
    assert!(!app.roaming.join("backups").exists());
    let restarted = Cleanup::new(app.roaming, app.local);
    assert!(restarted.status().unwrap().is_none());
}

#[test]
fn verified_backup_is_restorable_and_only_old_data_is_removed() {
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
    let zip_path = app.decide(true).unwrap().unwrap();
    assert_eq!(zip_path.parent().unwrap(), info.backup_dir);
    let mut zip = ZipArchive::new(File::open(zip_path).unwrap()).unwrap();
    assert_eq!(zip.len(), 3);
    for (path, data) in [
        ("comic.db", DB),
        ("thumb_cache/42.jpg", b"jpeg"),
        ("thumb_cache/42.version.json", b"{}"),
    ] {
        let mut bytes = Vec::new();
        zip.by_name(&format!("Roaming/{path}"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, data);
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
fn backup_creation_failure_preserves_everything_for_retry() {
    let (_tmp, app) = fixture();
    legacy(&app);
    app.status().unwrap().unwrap();
    fs::write(app.roaming.join("backups"), b"occupied").unwrap();
    assert!(app.decide(true).is_err());
    assert_eq!(app.inventory().unwrap().len(), 3);
    assert!(!app.roaming.join(MARKER).exists());
    fs::remove_file(app.roaming.join("backups")).unwrap();
    assert!(app.decide(true).unwrap().unwrap().is_file());
    assert!(!app.roaming.join("thumb_cache").exists());
}

#[test]
fn changed_or_corrupt_backup_cannot_trigger_deletion() {
    let (_tmp, app) = fixture();
    legacy(&app);
    let items = app.inventory().unwrap();
    let path = app.backup(&items).unwrap();
    fs::write(app.roaming.join("thumb_cache/42.jpg"), b"diff").unwrap();
    assert!(app.verify_and_clear(&items, &path, None).is_err());
    fs::write(&path, b"invalid zip").unwrap();
    assert!(app.verify_and_clear(&items, &path, None).is_err());
    assert_eq!(app.inventory().unwrap().len(), 3);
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
    assert!(app.decide(true).is_ok());
}
