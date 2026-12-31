use super::*;
use tempfile::TempDir;
fn fixture() -> Result<(TempDir, Store, PathBuf, PathBuf)> {
    let temp = tempfile::tempdir()?;
    let src = temp.path().join("來源");
    let dest = temp.path().join("目的");
    fs::create_dir(&src)?;
    fs::create_dir(&dest)?;
    let store = Store::managed_fixture(temp.path().join("app"))?;
    for name in ["a.txt", "b.txt", "c.txt"] {
        let p = src.join(name);
        fs::write(&p, b"abc")?;
        store.lock()?.edit(&p, |e| {
            e.tags = vec!["工作".into()];
            e.category = Some(name.into());
            e.cover = Some("cover.jpg".into());
        })?;
    }
    Ok((temp, store, src, dest))
}
fn submit(store: &Store, from: &Path, to: &Path, cancel: bool) -> Result<()> {
    let mut job = Job::new(store, None, "sync".into(), "ask".into());
    if cancel {
        job.cancel_after = Some(3);
    }
    let result = job.run(
        ["a.txt", "b.txt", "c.txt"]
            .map(|p| from.join(p).display().to_string())
            .to_vec(),
        to,
        "move",
    )?;
    assert_eq!(result.completed.len(), if cancel { 1 } else { 3 });
    assert_eq!(result.cancelled, cancel);
    assert_eq!(result.pending.len(), if cancel { 2 } else { 0 });
    Ok(())
}
fn release(store: &Store) -> Result<()> {
    let mut lib = store.lock()?;
    lib.sync.hold = false;
    lib.sync.status.pending = false;
    store.queue(&mut lib, None);
    Ok(())
}

#[test]
fn async_visible_before_disk_and_interruptible() -> Result<()> {
    let (_t, s, src, dst) = fixture()?;
    s.lock()?.sync.hold = true;
    submit(&s, &src, &dst, true)?;
    assert_eq!(read_metadata(&src)?.files.len(), 3);
    assert!(read_metadata(&dst)?.files.is_empty());
    {
        let mut lib = s.lock()?;
        assert!(lib.sync.busy());
        assert_eq!(lib.read(&src)?.files.len(), 2);
        assert_eq!(
            lib.read(&dst)?.files["a.txt"].category.as_deref(),
            Some("a.txt")
        );
        assert!(lib.rows.contains_key(&key(&dst.join("a.txt"))));
        assert!(!lib.rows.contains_key(&key(&src.join("a.txt"))));
        assert_eq!(lib.item(&dst.join("a.txt"))?.tags.len(), 1);
        assert_eq!(lib.sync.work.as_ref().unwrap().touched.len(), 2);
    }
    release(&s)?;
    drop(s.settled()?);
    assert_eq!(read_metadata(&src)?.files.len(), 2);
    assert_eq!(read_metadata(&dst)?.files.len(), 1);
    undo::perform(&s, false)?;
    assert_eq!(read_metadata(&src)?.files.len(), 3);
    undo::perform(&s, true)?;
    assert_eq!(
        read_metadata(&dst)?.files["a.txt"].cover.as_deref(),
        Some("cover.jpg")
    );
    Ok(())
}

#[test]
fn merged_chain_handles_intermediate_folder_and_two_undos() -> Result<()> {
    let (temp, s, src, dst) = fixture()?;
    let last = temp.path().join("最終");
    fs::create_dir(&last)?;
    s.lock()?.sync.hold = true;
    submit(&s, &src, &dst, false)?;
    submit(&s, &dst, &last, false)?;
    assert_eq!(s.lock()?.sync.work.as_ref().unwrap().log.moves.len(), 6);
    assert!(!s.lock()?.rows.contains_key(&key(&dst.join("a.txt"))));
    release(&s)?;
    undo::perform(&s, false)?;
    assert_eq!(read_metadata(&dst)?.files.len(), 3);
    undo::perform(&s, false)?;
    assert_eq!(read_metadata(&src)?.files.len(), 3);
    undo::perform(&s, true)?;
    undo::perform(&s, true)?;
    assert_eq!(read_metadata(&last)?.files.len(), 3);
    Ok(())
}

#[test]
fn replay_after_interruption_at_each_write_is_idempotent() -> Result<()> {
    for stage in 0..5 {
        let (t, s, src, dst) = fixture()?;
        let root = t.path().join("app");
        s.lock()?.sync.hold = true;
        submit(&s, &src, &dst, true)?;
        let work = s.lock()?.sync.work.clone().unwrap();
        if stage == 0 {
            fs::rename(dst.join("a.txt"), src.join("a.txt"))?;
        }
        if stage >= 2 {
            atomic_json(
                &storage::ensure_ctp(&dst)?.join("metadata.json"),
                &work.docs[&key(&dst)],
            )?;
        }
        if stage >= 3 {
            atomic_json(&src.join(".ctp/metadata.json"), &work.docs[&key(&src)])?;
        }
        if stage >= 4 {
            atomic_json(
                &root.join("search.index"),
                &s.lock()?.index_snapshot().unwrap(),
            )?;
        }
        drop(s);
        for _ in 0..2 {
            let reopened = Store::managed_fixture(root.clone())?;
            reopened.recover_moves(None)?;
            let l = reopened.settled()?;
            assert_eq!(l.rows.len(), 3);
            assert!(l
                .rows
                .contains_key(&key(&if stage == 0 { &src } else { &dst }.join("a.txt"))));
            assert_eq!(read_metadata(&dst)?.files.len(), usize::from(stage != 0));
            assert!(!root.join(LOG).exists());
        }
    }
    Ok(())
}

#[test]
fn external_metadata_conflict_is_preserved_and_retry_works() -> Result<()> {
    let (t, s, src, dst) = fixture()?;
    s.lock()?.sync.hold = true;
    submit(&s, &src, &dst, false)?;
    let path = storage::ensure_ctp(&dst)?.join("metadata.json");
    let mut doc = Metadata::default();
    doc.folder.category = Some("external".into());
    atomic_json(&path, &doc)?;
    release(&s)?;
    assert!(s.settled().is_err());
    assert_eq!(
        read_metadata(&dst)?.folder.category.as_deref(),
        Some("external")
    );
    let unrelated = t.path().join("unrelated");
    fs::create_dir(&unrelated)?;
    let other = unrelated.join("other");
    fs::write(&other, b"other")?;
    s.run(|lib| lib.edit(&other, |e| e.category = Some("unrelated".into())))
        .unwrap();
    assert!(s
        .run(|lib| lib.edit(&dst.join("a.txt"), |e| e.category = Some("conflict".into())))
        .is_err());
    assert_eq!(
        read_metadata(&unrelated)?.files["other"]
            .category
            .as_deref(),
        Some("unrelated")
    );
    assert!(t.path().join("app").join(LOG).exists());
    fs::remove_file(&path)?;
    s.recover_moves(None)?;
    drop(s.settled()?);
    assert_eq!(read_metadata(&dst)?.files.len(), 3);
    Ok(())
}
#[test]
fn ambiguous_restart_does_not_tag_replaced_file() -> Result<()> {
    let (t, s, src, dst) = fixture()?;
    s.lock()?.sync.hold = true;
    submit(&s, &src, &dst, false)?;
    fs::rename(dst.join("a.txt"), dst.join("elsewhere"))?;
    fs::write(dst.join("a.txt"), b"xyz")?;
    let next = Store::managed_fixture(t.path().join("app"))?;
    assert!(next.recover_moves(None).is_err());
    assert!(next.settled().is_err());
    assert!(read_metadata(&dst)?.files.is_empty());
    assert_eq!(read_metadata(&src)?.files.len(), 3);
    Ok(())
}

#[test]
fn replay_counts_after_reuse_of_source_path() -> Result<()> {
    let (temp, s, src, dst) = fixture()?;
    let other = temp.path().join("third");
    fs::create_dir(&other)?;
    let name = "a.txt";
    let from = src.join(name);
    let next = other.join(name);
    fs::write(&next, b"different")?;
    {
        let mut l = s.lock()?;
        l.sync.hold = true;
        l.edit(&next, |e| e.tags = vec!["第二筆".into()])?;
        l.history.insert(key(&from), 5);
        l.history.insert(key(&next), 7);
        l.save_history()?;
    }
    for (p, to) in [(&from, &dst), (&next, &src)] {
        let report = Job::new(&s, None, "sync".into(), "ask".into()).run(
            vec![p.display().to_string()],
            to,
            "move",
        )?;
        assert_eq!(report.completed.len(), 1);
    }
    let other_store = Store::managed_fixture(temp.path().join("app"))?;
    other_store.recover_moves(None)?;
    let l = other_store.settled()?;
    assert_eq!(l.history[&key(&from)], 7);
    assert_eq!(l.history[&key(&dst.join(name))], 5);
    Ok(())
}
