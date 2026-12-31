//! A single session owns this history. Each foreground command captures only
//! files actually replaced, not a snapshot of the entire library or its index.
use crate::storage::{self, key, within, Library, Store};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::{BTreeSet, VecDeque},
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tauri::{Manager, State};

#[derive(Default)]
pub(crate) struct History {
    past: VecDeque<Batch>,
    future: Vec<Batch>,
}

struct Batch {
    label: &'static str,
    edits: Vec<Change>,
    merge: bool,
    record: bool,
}
thread_local! {
    static CURRENT: RefCell<Option<Batch>> = const {RefCell::new(None)};
}
pub(crate) struct Capture;
pub(crate) fn begin(label: &'static str, record: bool) -> Capture {
    CURRENT.with(|slot| {
        debug_assert!(slot.borrow().is_none());
        *slot.borrow_mut() = Some(Batch {
            label,
            edits: vec![],
            merge: false,
            record,
        });
    });
    Capture
}
impl Drop for Capture {
    fn drop(&mut self) {
        CURRENT.with(|s| {
            s.take();
        });
    }
}
pub(crate) fn merge_rename() {
    CURRENT.with(|s| {
        if let Some(b) = s.borrow_mut().as_mut() {
            b.merge = true;
        }
    });
}
fn push(change: Change) {
    CURRENT.with(|s| {
        if let Some(b) = s.borrow_mut().as_mut() {
            b.edits.push(change)
        }
    });
}
pub(crate) fn checkpoint() -> usize {
    CURRENT.with(|s| {
        let mut current = s.borrow_mut();
        let Some(batch) = current.as_mut() else {
            return 0;
        };
        // Fold successive metadata writes in completed items only. A failed
        // item can still be rolled back independently of earlier successes.
        let mut positions = std::collections::HashMap::<PathBuf, usize>::new();
        let mut edits = Vec::with_capacity(batch.edits.len());
        for mut change in batch.edits.drain(..) {
            if let Change::Json {
                path,
                expected,
                next,
            } = &mut change
            {
                if let Some(Change::Json { expected: prev, .. }) =
                    positions.get(path).and_then(|i| edits.get_mut(*i))
                {
                    if prev == next {
                        *prev = expected.take();
                        continue;
                    }
                }
                positions.insert(path.clone(), edits.len());
            }
            edits.push(change);
        }
        batch.edits = edits;
        batch.edits.len()
    })
}
pub(crate) fn rollback(lib: &mut Library, start: usize) -> Result<()> {
    let mut changes = CURRENT
        .with(|s| s.borrow_mut().as_mut().map(|b| b.edits.split_off(start)))
        .unwrap_or_default();
    if let Err(e) = replay(&mut changes, lib, true) {
        for edit in changes {
            push(edit);
        }
        return Err(e);
    }
    Ok(())
}
impl Capture {
    pub(crate) fn finish(self, lib: &mut Library) {
        let mut b = CURRENT.with(|s| s.take()).unwrap();
        if b.edits.is_empty() {
            return;
        }
        crate::platform::changed();
        if !b.record
            || b.edits
                .iter()
                .all(|e| matches!(e,Change::Json{path,..} if path.ends_with("history.json")))
        {
            return;
        }
        if b.merge && lib.undo.past.back().is_some_and(|b| b.label == "重新命名") {
            lib.undo.past.back_mut().unwrap().edits.append(&mut b.edits);
        } else {
            if b.label == "編輯" {
                b.label =
                    if b.edits.iter().any(|e| matches!(e, Change::Rename { .. })) {
                        "重新命名"
                    } else if b.edits.iter().any(
                        |e| matches!(e,Change::Json{path,..} if path.ends_with("tag-groups.json")),
                    ) {
                        "標籤分組"
                    } else if b
                        .edits
                        .iter()
                        .any(|e| matches!(e,Change::Json{path,..} if path.ends_with("rules.json")))
                    {
                        "修改規則"
                    } else {
                        "編輯標籤與資料"
                    };
            }
            if lib.undo.past.len() >= 50 {
                lib.undo.past.pop_front();
            }
            lib.undo.past.push_back(b);
        }
        lib.undo.future.clear();
    }
}

pub(crate) type Before = Option<(PathBuf, Option<Vec<u8>>)>;
pub(crate) fn before_json(path: &Path) -> Result<Before> {
    if !CURRENT.with(|s| s.borrow().is_some())
        || !matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some("metadata.json" | "tags.json" | "rules.json" | "history.json" | "tag-groups.json")
        )
    {
        return Ok(None);
    }
    Ok(Some((path.to_owned(), read_optional(path)?)))
}
pub(crate) fn after_json(before: Before, after: Vec<u8>) {
    if let Some((path, old)) = before {
        if old.as_ref() != Some(&after) {
            push(Change::Json {
                path,
                expected: Some(after),
                next: old,
            });
        }
    }
}
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn matches_record(path: &Path, actual: &Option<Vec<u8>>, expected: &Option<Vec<u8>>) -> bool {
    if actual == expected {
        return true;
    }
    // A background fingerprint backfill does not constitute a manual edit.
    if !path.ends_with("metadata.json") {
        return false;
    }
    let normalize = |data: &Option<Vec<u8>>| -> Option<serde_json::Value> {
        let mut m: storage::Metadata = serde_json::from_slice(data.as_ref()?).ok()?;
        for e in m.files.values_mut() {
            e.fingerprint = None
        }
        serde_json::to_value(m).ok()
    };
    let old = normalize(expected);
    old.is_some() && old == normalize(actual)
}
fn replace_json(path: &Path, expected: &Option<Vec<u8>>, next: &Option<Vec<u8>>) -> Result<()> {
    let actual = read_optional(path)?;
    ensure!(
        matches_record(path, &actual, expected),
        "資料已由外部修改，無法安全還原 {}",
        path.display()
    );
    if let Some(content) = next {
        if path.ends_with("metadata.json") {
            storage::ensure_ctp(path.parent().and_then(Path::parent).context("無效路徑")?)?;
        }
        let target = storage::write_target(path)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(".ctp-tmp-")
            .tempfile_in(target.parent().unwrap())?;
        tmp.write_all(content)?;
        tmp.as_file().sync_all()?;
        ensure!(&fs::read(tmp.path())? == content, "復原寫入驗證失敗");
        tmp.persist(target).map_err(|e| e.error)?;
    } else if actual.is_some() {
        fs::remove_file(path)?
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub(super) struct Stamp {
    entries: Vec<(PathBuf, u64, Option<SystemTime>)>,
    sidecars: Vec<PathBuf>,
}
impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        // Creating a cache alone is not a change to the user file.
        self.entries == other.entries
    }
}
impl Stamp {
    pub(super) fn require_write(
        &self,
        policy: &crate::policy::FolderPolicy,
        root: &Path,
    ) -> Result<()> {
        for relative in &self.sidecars {
            policy.require_write(&root.join(relative))?;
        }
        Ok(())
    }
    pub(super) fn excludes_cache(
        &self,
        policy: &crate::policy::FolderPolicy,
        src: &Path,
        dst: &Path,
    ) -> Result<bool> {
        for relative in &self.sidecars {
            if !policy.managed(&dst.join(relative))
                && src.join(relative).join(".ctp/thumbnails").try_exists()?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
pub(super) fn stamp(path: &Path) -> Result<Stamp> {
    let mut rows = Vec::new();
    let mut sidecars = Vec::new();
    for item in walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0
                || !e.file_name().eq_ignore_ascii_case(".ctp")
                    && !e.file_name().to_string_lossy().starts_with(".ctp-tmp-")
        })
    {
        let item = item?;
        let meta = fs::symlink_metadata(item.path())?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "略過重新解析點 {}",
                item.path().display()
            );
        }
        ensure!(
            meta.is_file() || meta.is_dir(),
            "略過連結 {}",
            item.path().display()
        );
        let (len, time) = if meta.is_file() {
            (meta.len(), Some(meta.modified()?))
        } else {
            // Watch the actual folder's labels, not regenerable thumbnails.
            // New image previews and deferred fingerprints must not block Undo.
            let sidecar = item.path().join(".ctp");
            if sidecar.try_exists()? {
                sidecars.push(item.path().strip_prefix(path)?.to_owned());
            }
            let marker = sidecar.join("metadata.json");
            let digest = if marker.try_exists()? {
                use sha2::{Digest, Sha256};
                let mut doc = storage::read_metadata(item.path())?;
                for record in doc.files.values_mut() {
                    record.fingerprint = None;
                }
                let bytes = Sha256::digest(serde_json::to_vec(&doc)?);
                u64::from_le_bytes(bytes[..8].try_into().unwrap())
            } else {
                0
            };
            (digest, None)
        };
        rows.push((item.path().strip_prefix(path)?.to_owned(), len, time));
    }
    rows.sort();
    Ok(Stamp {
        entries: rows,
        sidecars,
    })
}
fn check(path: &Path, mark: &Stamp) -> Result<()> {
    ensure!(
        stamp(path)? == *mark,
        "檔案已由外部修改，請先核對 {}",
        path.display()
    );
    Ok(())
}
pub(super) fn rename_no_replace(from: &Path, to: &Path) -> Result<()> {
    ensure!(
        !to.try_exists()? || key(from) == key(to),
        "目的位置已經存在 {}",
        to.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileW(a: *const u16, b: *const u16) -> i32;
        }
        let wide = |p: &Path| -> Result<Vec<u16>> {
            Ok(storage::write_target(p)?
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect())
        };
        let (a, b) = (wide(from)?, wide(to)?);
        // SAFETY: Both paths are null-terminated and alive for this call.
        if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(windows))]
    fs::rename(from, to)?;
    Ok(())
}

enum Change {
    Json {
        path: PathBuf,
        expected: Option<Vec<u8>>,
        next: Option<Vec<u8>>,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
        mark: Stamp,
    },
    Park {
        path: PathBuf,
        backup_parent: PathBuf,
        parked: Option<tempfile::TempDir>,
        mark: Stamp,
    },
    Trash {
        path: PathBuf,
        item: Option<trash::TrashItem>,
        mark: Stamp,
    },
}

pub(super) fn renamed(from: &Path, to: &Path, mark: Stamp) {
    push(Change::Rename {
        from: to.into(),
        to: from.into(),
        mark,
    });
}
pub(super) fn created(path: &Path, mark: Stamp) {
    push(Change::Park {
        path: path.into(),
        backup_parent: path.parent().unwrap().to_owned(),
        parked: None,
        mark,
    });
}

fn park(path: &Path, base: &Path) -> Result<tempfile::TempDir> {
    let tmp = tempfile::Builder::new()
        .prefix(".ctp-tmp-undo-")
        .tempdir_in(fs::canonicalize(base)?)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn SetFileAttributesW(name: *const u16, flags: u32) -> i32;
        }
        let w: Vec<u16> = tmp
            .path()
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: The new temporary directory path is NUL terminated.
        unsafe {
            SetFileAttributesW(w.as_ptr(), 2);
        }
    }
    rename_no_replace(path, &tmp.path().join("payload"))?;
    Ok(tmp)
}
pub(super) fn stash(path: &Path, mark: Stamp) -> Result<()> {
    stash_in(path, mark, path.parent().context("無法移動根目錄")?)
}
pub(super) fn stash_in(path: &Path, mark: Stamp, base: &Path) -> Result<()> {
    check(path, &mark)?;
    let parked = Some(park(path, base)?);
    push(Change::Park {
        path: path.into(),
        backup_parent: base.to_owned(),
        parked,
        mark,
    });
    Ok(())
}

pub fn clear_undo(store: &Store) {
    if let Ok(mut lib) = store.lock() {
        let history = std::mem::take(&mut lib.undo);
        drop(lib);
        drop(history);
    }
}

#[cfg(windows)]
pub(super) fn com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T> {
    use windows::Win32::System::Com::*;
    // SAFETY: Called on a blocking thread. Only successful initialization is balanced.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = f();
        if initialized {
            CoUninitialize();
        }
        Ok(result?)
    }
}

fn recycle(path: &Path) -> Result<trash::TrashItem> {
    let old = trash::os_limited::list()?
        .into_iter()
        .map(|v| v.id)
        .collect::<std::collections::HashSet<_>>();
    #[cfg(windows)]
    com(|| {
        use windows::{
            core::HSTRING,
            Win32::{System::Com::*, UI::Shell::*},
        };
        // SAFETY: COM is initialized on this thread. Shell owns every interface.
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(
                FOFX_RECYCLEONDELETE
                    | FOF_ALLOWUNDO
                    | FOF_NO_UI
                    | FOF_WANTNUKEWARNING
                    | FOFX_EARLYFAILURE,
            )?;
            let target: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            op.DeleteItem(&target, None)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() {
                return Err(windows::core::Error::from_win32());
            }
            Ok(())
        }
    })?;
    #[cfg(not(windows))]
    trash::delete(path)?;
    ensure!(!path.try_exists()?, "尚未移至資源回收筒 {}", path.display());
    let mut candidates = trash::os_limited::list()?
        .into_iter()
        .filter(|v| !old.contains(&v.id) && key(&v.original_parent) == key(path.parent().unwrap()));
    let mut item = candidates
        .find(|v| {
            key(&v.original_path()) == key(path)
                || path
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case(v.name.as_str()))
        })
        .context("已移至資源回收筒，無法取得唯一復原資訊，請透過系統還原")?;
    item.name = storage::file_name(path)?;
    Ok(item)
}
pub(super) fn recycled(path: &Path) -> Result<()> {
    let mark = stamp(path)?;
    let item = recycle(path)?;
    push(Change::Trash {
        path: path.into(),
        item: Some(item),
        mark,
    });
    Ok(())
}
impl Drop for Change {
    fn drop(&mut self) {
        let Self::Park { parked, mark, .. } = self else {
            return;
        };
        let Some(temp) = parked.take() else { return };
        // TempDir's default recursive cleanup would also delete unrelated
        // files placed inside the hidden directory by another process.
        let payload = temp.path().join("payload");
        let unchanged = fs::read_dir(temp.path())
            .is_ok_and(|mut entries| entries.all(|e| e.is_ok_and(|e| e.file_name() == "payload")))
            && check(&payload, mark).is_ok();
        if !unchanged {
            let _ = temp.keep();
        }
    }
}
impl Change {
    fn authorize(&self, lib: &Library) -> Result<()> {
        let check_location = |path: &Path, mark: &Stamp| -> Result<()> {
            mark.require_write(&lib.policy, path)?;
            // A cache or a new association may have appeared after this
            // operation. Check the live location before replay begins.
            if path.is_dir() {
                stamp(path)?.require_write(&lib.policy, path)?;
            } else if let Some(dir) = path.parent() {
                if !lib.policy.writable(dir) && dir.is_dir() {
                    super::transfer::check_file_removal(lib, path, &storage::read_metadata(dir)?)?;
                }
            }
            Ok(())
        };
        match self {
            Self::Json { path, .. } if path.ends_with("metadata.json") => {
                let dir = path
                    .parent()
                    .and_then(Path::parent)
                    .context("無效的標籤路徑")?;
                lib.policy.require_write(dir)?;
            }
            Self::Rename { from, to, mark } => {
                check_location(from, mark)?;
                check_location(to, mark)?;
            }
            Self::Park { path, mark, .. } | Self::Trash { path, mark, .. } => {
                check_location(path, mark)?
            }
            _ => {}
        }
        Ok(())
    }
    fn toggle(&mut self) -> Result<()> {
        match self {
            Self::Json {
                path,
                expected,
                next,
            } => {
                replace_json(path, expected, next)?;
                std::mem::swap(expected, next);
            }
            Self::Rename { from, to, mark } => {
                check(from, mark)?;
                rename_no_replace(from, to)?;
                std::mem::swap(from, to);
            }
            Self::Park {
                path,
                backup_parent,
                parked,
                mark,
            } => {
                if let Some(temp) = parked.as_ref() {
                    let src = temp.path().join("payload");
                    check(&src, mark)?;
                    rename_no_replace(&src, path)?;
                    // Remove only an empty directory after restoring the payload.
                    if let Some(old) = parked.take() {
                        let _ = fs::remove_dir(old.keep());
                    }
                } else {
                    check(path, mark)?;
                    *parked = Some(park(path, backup_parent)?);
                }
            }
            Self::Trash { path, item, mark } => {
                if let Some(old) = item.as_ref() {
                    ensure!(!path.try_exists()?, "同名項目已存在 {}", path.display());
                    trash::os_limited::restore_all([old.clone()])?;
                    ensure!(path.try_exists()?, "系統未還原 {}", path.display());
                    *item = None;
                } else {
                    check(path, mark)?;
                    *item = Some(recycle(path)?);
                }
            }
        }
        Ok(())
    }
}
fn refresh(lib: &mut Library, changes: &[Change]) -> Result<()> {
    let mut directories = BTreeSet::new();
    let mut trees = BTreeSet::new();
    for change in changes {
        match change {
            Change::Json { path, .. } if path.ends_with("metadata.json") => {
                directories.insert(path.parent().unwrap().parent().unwrap().to_owned());
            }
            Change::Json { path, .. } if path.ends_with("tags.json") => {
                lib.tags = storage::load_json(path)?.unwrap_or_default()
            }
            Change::Json { path, .. } if path.ends_with("rules.json") => {
                lib.rules = storage::load_json(path)?.unwrap_or_default()
            }
            Change::Json { path, .. } if path.ends_with("history.json") => {
                lib.history = storage::load_json(path)?.unwrap_or_default()
            }
            Change::Json { .. } => {}
            Change::Rename { from, to, .. } => {
                trees.insert(from.clone());
                trees.insert(to.clone());
            }
            Change::Park { path, .. } | Change::Trash { path, .. } => {
                trees.insert(path.clone());
            }
        }
    }
    for root in trees {
        let prefix = key(&root);
        if lib.scanning {
            lib.touched.insert(prefix.clone());
        }
        lib.rows.retain(|k, _| !within(k, &prefix));
        lib.dirty = true;
        if root.is_dir() {
            for entry in walkdir::WalkDir::new(&root).into_iter().filter_entry(|e| {
                !e.file_name().eq_ignore_ascii_case(".ctp")
                    && !e.file_name().to_string_lossy().starts_with(".ctp-tmp-")
            }) {
                let e = entry?;
                if e.file_type().is_dir() && e.path().join(".ctp/metadata.json").exists() {
                    directories.insert(e.into_path());
                }
            }
        } else if let Some(d) = root.parent() {
            directories.insert(d.into());
        }
    }
    for dir in directories {
        if dir.is_dir() {
            lib.ingest(&dir, &storage::read_metadata(&dir)?)?;
        }
    }
    lib.revision += 1;
    lib.flush()
}
fn replay(changes: &mut [Change], lib: &mut Library, recovering: bool) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    // Validate the entire batch before touching a single file. Recovery is
    // the inverse of an already-authorized command under the same lock.
    if !recovering {
        for change in changes.iter() {
            change.authorize(lib)?;
        }
    }
    for i in (0..changes.len()).rev() {
        if let Err(err) = changes[i].toggle() {
            for applied in &mut changes[i + 1..] {
                applied
                    .toggle()
                    .with_context(|| format!("{err:#}，已中斷，部分變更未能回復"))?;
            }
            return Err(err);
        }
    }
    if let Err(e) = refresh(lib, changes) {
        if recovering {
            lib.status = "partial";
            return Ok(());
        }
        // Refresh failed after the filesystem work. Restore its prior
        // direction so the same history entry can be retried safely.
        for applied in changes.iter_mut() {
            applied
                .toggle()
                .with_context(|| format!("{e:#}，還原失敗，請核對檔案"))?;
        }
        let _ = refresh(lib, changes);
        return Err(e);
    }
    changes.reverse();
    Ok(())
}

#[derive(Serialize)]
pub struct UndoState {
    undo: Option<String>,
    redo: Option<String>,
}
fn state(lib: &Library) -> UndoState {
    UndoState {
        undo: lib.undo.past.back().map(|b| b.label.into()),
        redo: lib.undo.future.last().map(|b| b.label.into()),
    }
}
#[tauri::command]
pub async fn undo_state(store: State<'_, Store>) -> Result<UndoState, String> {
    Ok(state(&*store.lock().map_err(|e| e.to_string())?))
}
pub(super) fn perform(store: &Store, redo: bool) -> Result<UndoState> {
    let mut lib = store.settled()?;
    let mut batch = if redo {
        lib.undo.future.pop()
    } else {
        lib.undo.past.pop_back()
    }
    .context("沒有可復原或重做的操作")?;
    let result = replay(&mut batch.edits, &mut lib, false);
    if redo == result.is_ok() {
        lib.undo.past.push_back(batch)
    } else {
        lib.undo.future.push(batch)
    }
    result?;
    crate::platform::changed();
    Ok(state(&lib))
}
async fn trigger(app: tauri::AppHandle, redo: bool) -> Result<UndoState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = super::transfer::exclusive().map_err(|e| e.to_string())?;
        perform(&app.state::<Store>(), redo).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn undo_action(app: tauri::AppHandle) -> Result<UndoState, String> {
    trigger(app, false).await
}
#[tauri::command]
pub async fn redo_action(app: tauri::AppHandle) -> Result<UndoState, String> {
    trigger(app, true).await
}
