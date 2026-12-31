//! Shared transfer engine. Stream and verify data outside the Library lock.
//! The final name is reserved only after copying succeeds. The journal records
//! published changes in the same order so a failed item can be rolled back.
use super::undo;
use crate::storage::{self, file_name, key, within, Library, Store};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State};
mod batch;
pub use batch::*;
#[cfg(test)]
mod tests;

static FILE_OPERATION: Mutex<()> = Mutex::new(());
// Never wait on the window thread, even while a transfer awaits a conflict choice.
pub(crate) fn file_operation_running() -> bool {
    matches!(
        FILE_OPERATION.try_lock(),
        Err(std::sync::TryLockError::WouldBlock)
    )
}

pub(super) fn exclusive() -> Result<MutexGuard<'static, ()>> {
    FILE_OPERATION
        .try_lock()
        .map_err(|_| anyhow!("其他檔案操作進行中，請稍後再試"))
}
struct Control {
    paused: bool,
    cancelled: bool,
    choice: Option<(String, bool)>,
    waiting: bool,
}
type Shared = Arc<(Mutex<Control>, Condvar)>;
static ACTIVE: Mutex<Option<(String, Shared)>> = Mutex::new(None);
struct Registration;
impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None
        }
    }
}
fn control() -> Shared {
    Arc::new((
        Mutex::new(Control {
            paused: false,
            cancelled: false,
            choice: None,
            waiting: false,
        }),
        Condvar::new(),
    ))
}
fn is_choice(command: &str) -> bool {
    matches!(command, "replace" | "keepBoth" | "skip")
}
#[tauri::command]
pub fn transfer_control(
    job_id: String,
    command: String,
    apply_all: Option<bool>,
) -> Result<(), String> {
    let active = ACTIVE.lock().map_err(|_| "傳輸狀態無法使用")?;
    let (_, shared) = active
        .as_ref()
        .filter(|(id, _)| id == &job_id)
        .ok_or("傳輸已結束")?;
    let mut state = shared.0.lock().map_err(|_| "傳輸狀態無法使用")?;
    match command.as_str() {
        "pause" => state.paused = true,
        "resume" => state.paused = false,
        "cancel" => state.cancelled = true,
        value if is_choice(value) && state.waiting => {
            state.choice = Some((command, apply_all.unwrap_or(false)))
        }
        _ => return Err("無效的傳輸操作".into()),
    }
    shared.1.notify_all();
    Ok(())
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    job_id: String,
    stage: &'static str,
    source: String,
    destination: String,
    completed: usize,
    total: usize,
    bytes: u64,
    total_bytes: u64,
    speed: f64,
    eta: f64,
    item_bytes: u64,
    item_total: u64,
}
#[derive(Serialize)]
struct Done {
    source: String,
    destination: String,
}
#[derive(Serialize)]
pub(super) struct Failure {
    path: String,
    pub(super) error: String,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferReport {
    job_id: String,
    completed: Vec<Done>,
    skipped: Vec<String>,
    pub(super) failed: Vec<Failure>,
    pending: Vec<String>,
    cancelled: bool,
}

pub(super) fn validate_path(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && path.parent().is_some(),
        "請選擇一般檔案或資料夾"
    );
    ensure!(
        !path.components().any(|part| {
            let value = part.as_os_str().to_string_lossy();
            value.eq_ignore_ascii_case(".ctp") || value.starts_with(".ctp-tmp-") || value == ".."
        }),
        "不能操作保留目錄或不明路徑"
    );
    file_name(path)?;
    Ok(())
}
fn same_volume(from: &Path, to: &Path) -> Result<bool> {
    #[cfg(windows)]
    {
        let a = fs::canonicalize(from)?;
        let b = fs::canonicalize(to)?;
        Ok(a.components()
            .next()
            .zip(b.components().next())
            .is_some_and(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b.as_os_str())))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::metadata(from)?.dev() == fs::metadata(to)?.dev())
    }
}
fn plain(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "不處理連結或重新解析點 {}",
            path.display()
        );
    }
    ensure!(m.is_file() || m.is_dir(), "不處理連結 {}", path.display());
    Ok(m)
}
fn tree(path: &Path) -> impl Iterator<Item = walkdir::Result<walkdir::DirEntry>> {
    walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with(".ctp-tmp-"))
}

pub(super) fn check_file_removal(
    lib: &Library,
    path: &Path,
    doc: &storage::Metadata,
) -> Result<()> {
    let dir = path.parent().context("無效路徑")?;
    let name = doc.resolve_name(path)?;
    if doc.files.contains_key(&name)
        || doc.evaluated.contains(&name)
        || lib.rows.contains_key(&key(path))
    {
        lib.policy.require_write(dir)?;
    }
    Ok(())
}

// Only cache files produced by this application can be omitted. Preserve
// arbitrary files even if a user placed them under .ctp/thumbnails.
fn generated_thumbnail(path: &Path) -> Result<bool> {
    const PREFIX: &[u8] = b"\xff\xd8\xff\xef\x00\x26CTP1";
    if !path
        .parent()
        .is_some_and(|p| p.ends_with(".ctp/thumbnails"))
        || !path.extension().is_some_and(|s| s == "jpg")
        || !path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Ok(false);
    }
    let mut header = [0; PREFIX.len()];
    let mut file = fs::File::open(path)?;
    if file.metadata()?.len() < PREFIX.len() as u64 {
        return Ok(false);
    }
    file.read_exact(&mut header)?;
    Ok(header == PREFIX)
}

#[cfg(windows)]
fn shortcut(from: &Path, to: &Path) -> Result<()> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{System::Com::*, UI::Shell::*},
    };
    undo::com(|| {
        // SAFETY: CoInitializeEx is scoped to the current worker thread.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(from.as_os_str()))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(to.as_os_str()), true)
        }
    })
}
#[cfg(not(windows))]
fn shortcut(_: &Path, _: &Path) -> Result<()> {
    bail!("僅支援 Windows 捷徑")
}

struct Job<'a> {
    #[cfg(test)]
    force_cross_volume: bool,
    #[cfg(test)]
    simulate_external_edit: bool,
    #[cfg(test)]
    cancel_after: Option<u64>,
    store: &'a Store,
    app: Option<&'a tauri::AppHandle>,
    shared: Shared,
    conflict: String,
    p: Progress,
    report: TransferReport,
    start: Instant,
    last: Instant,
    paused: Duration,
}
impl<'a> Job<'a> {
    fn new(
        store: &'a Store,
        app: Option<&'a tauri::AppHandle>,
        id: String,
        conflict: String,
    ) -> Self {
        Self {
            #[cfg(test)]
            cancel_after: None,
            #[cfg(test)]
            force_cross_volume: false,
            #[cfg(test)]
            simulate_external_edit: false,
            store,
            app,
            shared: control(),
            conflict,
            p: Progress {
                job_id: id.clone(),
                ..Default::default()
            },
            report: TransferReport {
                job_id: id,
                ..Default::default()
            },
            start: Instant::now(),
            last: Instant::now(),
            paused: Duration::ZERO,
        }
    }
    fn emit(&mut self, stage: &'static str) {
        self.last = Instant::now();
        self.p.stage = stage;
        let elapsed = self
            .start
            .elapsed()
            .saturating_sub(self.paused)
            .as_secs_f64()
            .max(0.001);
        self.p.speed = self.p.bytes as f64 / elapsed;
        self.p.eta = self.p.total_bytes.saturating_sub(self.p.bytes) as f64 / self.p.speed.max(1.);
        if let Some(app) = self.app {
            let _ = app.emit("transfer-progress", &self.p);
        }
    }
    fn step(&mut self, n: u64) -> Result<()> {
        let shared = self.shared.clone();
        let mut state = shared.0.lock().unwrap();
        if state.paused {
            let start = Instant::now();
            self.emit("paused");
            while state.paused && !state.cancelled {
                state = shared.1.wait(state).unwrap();
            }
            self.paused += start.elapsed();
            self.emit("running");
        }
        ensure!(!state.cancelled, "已取消");
        self.p.bytes += n;
        #[cfg(test)]
        if self.cancel_after.is_some_and(|limit| self.p.bytes >= limit) {
            state.cancelled = true;
            bail!("已取消");
        }
        self.p.item_bytes += n;
        if self.last.elapsed() > Duration::from_millis(100) {
            self.emit(if self.p.stage == "planning" {
                "planning"
            } else {
                "running"
            })
        }
        Ok(())
    }
    fn decision(&mut self, source: &Path, dest: &Path) -> Result<String> {
        if is_choice(&self.conflict) {
            return Ok(self.conflict.clone());
        }
        self.p.source = source.display().to_string();
        self.p.destination = dest.display().to_string();
        let shared = self.shared.clone();
        let mut state = shared.0.lock().unwrap();
        state.waiting = true;
        let start = Instant::now();
        self.emit("conflict");
        while state.choice.is_none() && !state.cancelled {
            state = shared.1.wait(state).unwrap();
        }
        self.paused += start.elapsed();
        state.waiting = false;
        let (choice, all) = state.choice.take().context("已取消")?;
        if all {
            self.conflict = choice.clone();
        }
        self.emit("running");
        Ok(choice)
    }
    fn copy_bytes(&mut self, source: &Path, out: &mut fs::File) -> Result<()> {
        let mut input = fs::File::open(source)?;
        let before = input.metadata()?;
        let mut buf = vec![0; 512 * 1024];
        let mut checksum = Sha256::new();
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            checksum.update(&buf[..n]);
            self.step(n as u64)?;
        }
        out.set_modified(before.modified()?)?;
        out.sync_all()?;
        let mut verify = Sha256::new();
        use std::io::Seek;
        out.rewind()?;
        loop {
            self.step(0)?;
            let n = out.read(&mut buf)?;
            if n == 0 {
                break;
            }
            verify.update(&buf[..n]);
        }
        let after = fs::metadata(source)?;
        ensure!(
            before.len() == after.len() && before.modified()? == after.modified()?,
            "傳輸期間來源有變動"
        );
        ensure!(verify.finalize() == checksum.finalize(), "目的檔驗證失敗");
        Ok(())
    }
    fn copy_tree(
        &mut self,
        source: &Path,
        staged: &Path,
        destination: &Path,
        policy: &crate::policy::FolderPolicy,
    ) -> Result<()> {
        for e in tree(source).skip(1) {
            self.step(0)?;
            let e = e?;
            let info = plain(e.path())?;
            let out = staged.join(e.path().strip_prefix(source)?);
            if info.is_dir() {
                if e.file_name().eq_ignore_ascii_case(".ctp") {
                    let target = destination.join(e.path().parent().unwrap().strip_prefix(source)?);
                    policy.require_write(&target)?;
                    storage::ensure_ctp(out.parent().unwrap())?;
                } else if e.path().ends_with(".ctp/thumbnails")
                    && !policy.managed(
                        &destination.join(
                            e.path()
                                .parent()
                                .unwrap()
                                .parent()
                                .unwrap()
                                .strip_prefix(source)?,
                        ),
                    )
                {
                    // Create the directory lazily if it has non-cache content.
                    continue;
                } else {
                    fs::create_dir_all(&out)?
                }
            } else {
                if e.path()
                    .parent()
                    .is_some_and(|p| p.ends_with(".ctp/thumbnails"))
                {
                    let folder = e
                        .path()
                        .parent()
                        .unwrap()
                        .parent()
                        .unwrap()
                        .parent()
                        .unwrap();
                    if !policy.managed(&destination.join(folder.strip_prefix(source)?))
                        && generated_thumbnail(e.path())?
                    {
                        continue;
                    }
                    fs::create_dir_all(out.parent().unwrap())?;
                }
                let mut f = fs::OpenOptions::new()
                    .create_new(true)
                    .read(true)
                    .write(true)
                    .open(out)?;
                self.copy_bytes(e.path(), &mut f)?;
            }
        }
        Ok(())
    }
    fn available_copy(&mut self, dest: &Path, directory: bool, in_place: bool) -> Result<PathBuf> {
        let name = file_name(dest)?;
        let stem = if directory {
            name.as_str()
        } else {
            dest.file_stem().and_then(|s| s.to_str()).unwrap_or(&name)
        };
        let extension = &name[stem.len()..];
        let label = if in_place { " - 複製" } else { "" };
        let first = if in_place { 1 } else { 2 };
        for n in first..=1_000_000 {
            if n % 64 == 0 {
                self.step(0)?;
            }
            let number = if n == 1 {
                String::new()
            } else {
                format!(" ({n})")
            };
            let candidate = dest.with_file_name(format!("{stem}{label}{number}{extension}"));
            if !candidate.try_exists()? {
                validate_path(&candidate)?;
                return Ok(candidate);
            }
        }
        bail!("找不到可用檔名")
    }
    fn choose(
        &mut self,
        source: &Path,
        mut dest: PathBuf,
        move_it: bool,
    ) -> Result<Option<PathBuf>> {
        if !dest.try_exists()? {
            return Ok(Some(dest));
        }
        if key(source) == key(&dest) {
            if move_it {
                return Ok(None);
            }
            // Copying in place never replaces the original, even with "apply to all".
            return self.available_copy(&dest, source.is_dir(), true).map(Some);
        }
        let collision = undo::stamp(&dest)?;
        let choice = self.decision(source, &dest)?;
        match choice.as_str() {
            "skip" => return Ok(None),
            "keepBoth" => return self.available_copy(&dest, source.is_dir(), false).map(Some),
            "replace" => {
                ensure!(
                    key(&fs::canonicalize(source)?) != key(&fs::canonicalize(&dest)?),
                    "無法用原檔取代自己"
                );
                ensure!(undo::stamp(&dest)? == collision, "確認期間目的項目有變更");
                ensure!(
                    source.is_dir() == dest.is_dir()
                        || dest.extension().is_some_and(|v| v == "lnk"),
                    "無法以檔案取代資料夾，請保留兩者"
                );
            }
            _ => bail!("無效的同名處理方式"),
        }
        Ok(Some(std::mem::take(&mut dest)))
    }
    // Once published, both sides may be edited by another application.
    // Recheck all user files immediately before retiring the originals.
    fn confirm_copy(&mut self, source: &Path, dest: &Path) -> Result<()> {
        let before = undo::stamp(dest)?;
        #[cfg(test)]
        if self.simulate_external_edit {
            fs::write(dest.join("data"), b"externally changed")?;
        }
        let mut src_buf = vec![0u8; 512 * 1024];
        let mut dst_buf = vec![0u8; 512 * 1024];
        for it in walkdir::WalkDir::new(source) {
            self.step(0)?;
            let it = it?;
            ensure!(
                !it.file_name().to_string_lossy().starts_with(".ctp-tmp-"),
                "來源仍有暫存或其他操作進行中，已保留來源 {}",
                it.path().display()
            );
            let rel = it.path().strip_prefix(source)?;
            // Applying destination rules may rewrite metadata, and Tags mode
            // intentionally excludes app-generated previews. Verify every
            // other sidecar attachment just like an ordinary user file.
            if rel.ends_with(".ctp/metadata.json")
                || rel.ends_with(".ctp/thumbnails")
                || (it.file_type().is_file() && generated_thumbnail(it.path())?)
            {
                continue;
            }
            let out = if rel.as_os_str().is_empty() {
                dest.to_owned()
            } else {
                dest.join(rel)
            };
            let meta = plain(&out)?;
            if it.file_type().is_dir() {
                ensure!(meta.is_dir(), "目的資料夾有變更，已保留來源");
                continue;
            }
            ensure!(
                meta.is_file() && it.metadata()?.len() == meta.len(),
                "目的檔已變更，已保留來源 {}",
                out.display()
            );
            let mut src = fs::File::open(it.path())?;
            let mut dst = fs::File::open(&out)?;
            loop {
                self.step(0)?;
                let n = src.read(&mut src_buf)?;
                if n == 0 {
                    break;
                }
                dst.read_exact(&mut dst_buf[..n])?;
                ensure!(
                    src_buf[..n] == dst_buf[..n],
                    "目的檔已變更，已保留來源 {}",
                    out.display()
                );
            }
        }
        ensure!(before == undo::stamp(dest)?, "目的地已變更，已保留來源");
        Ok(())
    }
    fn one(
        &mut self,
        source: &Path,
        folder: &Path,
        action: &str,
        backup: &Path,
    ) -> Result<Option<PathBuf>> {
        validate_path(source)?;
        let info = plain(source)?;
        let is_dir = info.is_dir();
        let link = action == "link";
        let same = same_volume(source, folder)?;
        #[cfg(test)]
        let same = same && !self.force_cross_volume;
        let moving = action == "move" || action == "auto" && same;
        let name = file_name(source)?;
        let target = if link {
            folder.join(format!("{name}.lnk"))
        } else {
            folder.join(name)
        };
        validate_path(&target)?;
        if is_dir && !link {
            ensure!(
                !within(
                    &key(&fs::canonicalize(folder)?),
                    &key(&fs::canonicalize(source)?)
                ),
                "不能將資料夾放入自身或子目錄"
            );
        }
        let original_target = target.clone();
        let Some(dest) = self.choose(source, target, moving)? else {
            return Ok(None);
        };
        self.p.destination = dest.display().to_string();
        self.step(0)?;
        let replace = dest.try_exists()?;
        ensure!(
            !replace || dest == original_target,
            "副本名稱已被使用，請重新複製"
        );
        ensure!(
            !replace || (!link && is_dir) == dest.is_dir(),
            "無法以檔案取代資料夾，請保留兩者"
        );
        let policy = self.store.lock()?.policy.clone();
        let source_mark = undo::stamp(source)?;
        if is_dir && !link {
            source_mark.require_write(&policy, &dest)?;
            if moving {
                source_mark.require_write(&policy, source)?;
            }
        } else {
            let target = storage::read_metadata(folder)?;
            let actual = target.resolve_name(&dest)?;
            if target.files.contains_key(&actual)
                || target.evaluated.contains(&actual)
                || self.store.lock()?.rows.contains_key(&key(&dest))
            {
                policy.require_write(folder)?;
                ensure!(
                    !link && replace,
                    "目的位置已有整理資料，請先確認異動或保留兩者"
                );
            }
        }
        if replace && !link && is_dir {
            self.merge(source, &dest, action, moving, backup)?;
            return Ok(Some(dest));
        }
        let old_mark = if replace {
            Some(undo::stamp(&dest)?)
        } else {
            None
        };
        let source_dir = source.parent().unwrap();
        let source_doc = if !is_dir && !link {
            Some(storage::read_metadata(source_dir)?)
        } else {
            None
        };
        let before = if let Some(doc) = &source_doc {
            if moving {
                check_file_removal(&*self.store.lock()?, source, doc)?;
            }
            doc.files
                .get(&doc.resolve_name(source)?)
                .cloned()
                .unwrap_or_default()
        } else {
            Default::default()
        };
        if before.meaningful() {
            policy.require_write(folder)?;
        }
        let thumb = if is_dir || link || !policy.managed(folder) {
            None
        } else {
            crate::thumbnail_cache::take_copy(source, before.cover.as_deref())
        };
        let fast_move =
            moving && same && !(is_dir && source_mark.excludes_cache(&policy, source, &dest)?);
        let temp = if fast_move {
            None
        } else {
            let temp = tempfile::Builder::new()
                .prefix(".ctp-tmp-")
                .tempdir_in(fs::canonicalize(folder)?)?;
            let stage = temp
                .path()
                .join(if link { "payload.lnk" } else { "payload" });
            if link {
                shortcut(source, &stage)?;
            } else if is_dir {
                fs::create_dir(&stage)?;
                self.copy_tree(source, &stage, &dest, &policy)?;
            } else {
                let mut f = fs::OpenOptions::new()
                    .create_new(true)
                    .read(true)
                    .write(true)
                    .open(&stage)?;
                self.copy_bytes(source, &mut f)?;
            }
            Some((temp, stage))
        };
        self.step(0)?;
        let latest = undo::stamp(source)?;
        ensure!(latest == source_mark, "傳輸期間來源已變更");
        if is_dir && !link {
            latest.require_write(&policy, &dest)?;
            if moving {
                latest.require_write(&policy, source)?;
                ensure!(
                    !fast_move || !latest.excludes_cache(&policy, source, &dest)?,
                    "傳輸期間快取變更，請重試"
                );
            }
        }
        if let Some(mark) = old_mark {
            undo::stash(&dest, mark)?;
        }
        if let Some((_temp, stage)) = &temp {
            let mark = undo::stamp(stage)?;
            undo::rename_no_replace(stage, &dest)?;
            undo::created(&dest, mark);
        } else {
            undo::rename_no_replace(source, &dest)?;
            undo::renamed(source, &dest, source_mark.clone());
        }
        if link {
            return Ok(Some(dest));
        }
        if is_dir {
            self.apply_tree(source, &dest)?;
        } else {
            let mut lib = self.store.lock()?;
            let mut src = storage::read_metadata(source_dir)?;
            let old = src.resolve_name(source)?;
            let current = src.files.get(&old).cloned().unwrap_or_default();
            let mut doc = if key(source_dir) == key(folder) {
                src.clone()
            } else {
                storage::read_metadata(folder)?
            };
            let actual = doc.resolve_name(&dest)?;
            ensure!(
                replace || !doc.files.contains_key(&actual),
                "目的位置已有尚未確認的同名紀錄"
            );
            let had_record = doc.files.remove(&actual).is_some() | doc.evaluated.remove(&actual);
            let managed = lib.policy.managed(folder);
            let (extra, hits) = super::destination_tags(&lib, &dest)?;
            let mut entry = current;
            let valid_cover = before.cover == entry.cover;
            entry.tags.extend(extra);
            entry.stamp(&fs::metadata(&dest)?);
            if entry.meaningful() {
                doc.files.insert(file_name(&dest)?, entry.clone());
            }
            if super::folder_rule_presets::effective(&lib, folder)?.is_some() {
                doc.evaluated.insert(file_name(&dest)?);
            }
            if had_record || entry.meaningful() || doc.evaluated.contains(&file_name(&dest)?) {
                lib.commit(folder, doc)?;
            }
            super::assign_groups(&lib, hits)?;
            if valid_cover && managed {
                crate::thumbnail_cache::put_copy(&dest, entry.cover.as_deref(), thumb.as_deref())?;
            }
            transfer_counts(&mut lib, source, &dest, moving)?;
            lib.flush()?;
            if moving {
                if !same {
                    let expected_doc = serde_json::to_vec(&storage::read_metadata(folder)?)?;
                    drop(lib);
                    self.confirm_copy(source, &dest)?;
                    lib = self.store.lock()?;
                    ensure!(
                        expected_doc == serde_json::to_vec(&storage::read_metadata(folder)?)?,
                        "目的地標籤已變更，已保留來源"
                    );
                    let latest = storage::read_metadata(source_dir)?;
                    ensure!(
                        src.files.get(&old) == latest.files.get(&old),
                        "來源標籤已變更，已保留來源"
                    );
                    src = latest;
                    undo::stash_in(source, source_mark.clone(), backup)?;
                }
                if key(source_dir) == key(folder) {
                    src = storage::read_metadata(source_dir)?;
                }
                if src.files.remove(&old).is_some() | src.evaluated.remove(&old) {
                    lib.commit(source_dir, src)?;
                }
            }
        }
        if is_dir {
            let mut lib = self.store.lock()?;
            transfer_counts(&mut lib, source, &dest, moving)?;
            lib.flush()?;
            drop(lib);
            if moving {
                if !fast_move {
                    self.confirm_copy(source, &dest)?;
                    undo::stash_in(source, source_mark, backup)?;
                }
                let mut lib = self.store.lock()?;
                remove_rows(&mut lib, source);
            }
        }
        if fast_move {
            self.step(info.len().min(self.p.item_total))?;
        }
        Ok(Some(dest))
    }
    fn apply_tree(&mut self, source: &Path, dest: &Path) -> Result<()> {
        use super::folder_rule_presets::{effective, Compiled};
        for e in walkdir::WalkDir::new(dest).into_iter().filter_entry(|e| {
            !e.file_name().eq_ignore_ascii_case(".ctp")
                && !e.file_name().to_string_lossy().starts_with(".ctp-tmp-")
        }) {
            let e = e?;
            if !e.file_type().is_dir() {
                continue;
            }
            self.step(0)?;
            let dir = e.path();
            let mut doc = storage::read_metadata(dir)?;
            let baseline = serde_json::to_vec(&doc)?;
            let mut changed = false;
            let mut hits = BTreeSet::new();
            let from = source.join(dir.strip_prefix(dest)?);
            let managed = self.store.lock()?.policy.managed(dir);
            let rules = {
                let lib = self.store.lock()?;
                effective(&lib, dir)?
                    .map(|p| Compiled::new(&lib, &p))
                    .transpose()?
            };
            for file in fs::read_dir(dir)? {
                self.step(0)?;
                let file = file?;
                if !file.file_type()?.is_file() {
                    continue;
                }
                let p = file.path();
                let name = file_name(&p)?;
                let extra = if let Some(rules) = &rules {
                    changed |= doc.evaluated.insert(name.clone());
                    rules.labels(&name, false, &mut hits)
                } else {
                    vec![]
                };
                if !extra.is_empty() || doc.files.contains_key(&name) {
                    let record = doc.files.entry(name.clone()).or_default();
                    let old = record.clone();
                    record.tags.extend(extra);
                    record.tags.sort();
                    record.tags.dedup();
                    record.stamp(&file.metadata()?);
                    if managed && old.mtime != record.mtime && from.join(&name).exists() {
                        let thumb = crate::thumbnail_cache::take_copy(
                            &from.join(&name),
                            record.cover.as_deref(),
                        );
                        crate::thumbnail_cache::put_copy(
                            &p,
                            record.cover.as_deref(),
                            thumb.as_deref(),
                        )?;
                    }
                    changed |= old != *record;
                }
            }
            let mut lib = self.store.lock()?;
            ensure!(
                baseline == serde_json::to_vec(&storage::read_metadata(dir)?)?,
                "傳輸期間資料夾標籤已變更，請重新確認"
            );
            if changed {
                lib.commit(dir, doc)?;
            } else {
                lib.ingest(dir, &doc)?;
            }
            super::assign_groups(&lib, hits)?;
        }
        Ok(())
    }
    fn merge(
        &mut self,
        src: &Path,
        dst: &Path,
        action: &str,
        moving: bool,
        backup: &Path,
    ) -> Result<()> {
        // A merge combines known JSON fields and transfers per-file caches.
        // It cannot safely assign arbitrary sidecar attachments to either
        // directory. Never retire those files with the old source folder.
        let sidecar = src.join(".ctp");
        if sidecar.try_exists()? {
            for item in walkdir::WalkDir::new(&sidecar).min_depth(1) {
                self.step(0)?;
                let item = item?;
                let path = item.path();
                let relative = path.strip_prefix(&sidecar)?;
                let known = if plain(path)?.is_dir() {
                    relative == Path::new("thumbnails")
                } else {
                    relative == Path::new("metadata.json") || generated_thumbnail(path)?
                };
                ensure!(
                    known,
                    "來源含額外 .ctp 檔案，請選擇保留兩者以完整保留 {}",
                    path.display()
                );
            }
        }
        let mut lib = self.store.lock()?;
        let original = storage::read_metadata(src)?;
        let mut current = storage::read_metadata(dst)?;
        if original.folder.meaningful() {
            current.folder = original.folder.clone();
        }
        if original.preset.is_some() {
            current.preset = original.preset.clone();
        }
        if original.folder.meaningful() || original.preset.is_some() {
            lib.commit(dst, current)?;
        }
        drop(lib);
        let mut skipped = false;
        for child in fs::read_dir(src)? {
            let child = child?;
            if child.file_name().eq_ignore_ascii_case(".ctp")
                || child.file_name().to_string_lossy().starts_with(".ctp-tmp-")
            {
                continue;
            }
            self.step(0)?;
            if self.one(&child.path(), dst, action, backup)?.is_none() {
                self.report.skipped.push(child.path().display().to_string());
                skipped = true;
            }
        }
        let mut lib = self.store.lock()?;
        if let Some(count) = lib.history.get(&key(src)).copied() {
            lib.history.insert(key(dst), count);
            if moving && !skipped {
                lib.history.remove(&key(src));
            }
            lib.save_history()?;
        }
        if moving && !skipped {
            let contents = storage::read_metadata(src)?;
            ensure!(
                contents.folder == original.folder
                    && serde_json::to_vec(&contents.preset)?
                        == serde_json::to_vec(&original.preset)?,
                "來源資料夾的標籤或規則已變更，已保留來源"
            );
            ensure!(
                contents.files.is_empty(),
                "來源仍有對應不到檔案的紀錄，無法移除"
            );
            let mark = undo::stamp(src)?;
            ensure!(
                fs::read_dir(src)?
                    .all(|e| e.is_ok_and(|e| e.file_name().eq_ignore_ascii_case(".ctp"))),
                "來源仍有其他項目，無法移除"
            );
            undo::stash_in(src, mark, backup)?;
            remove_rows(&mut lib, src);
        }
        Ok(())
    }
    fn run(mut self, paths: Vec<String>, dest: &Path, action: &str) -> Result<TransferReport> {
        ensure!(
            matches!(action, "auto" | "copy" | "move" | "link" | "trash"),
            "未知的傳輸動作"
        );
        if action != "trash" {
            ensure!(plain(dest)?.is_dir(), "目的地並非資料夾");
        }
        let label = match action {
            "copy" => "複製",
            "move" => "搬移",
            "link" => "建立捷徑",
            "trash" => "移至資源回收筒",
            _ => "檔案傳輸",
        };
        let capture = undo::begin(label, true);
        let mut seen = BTreeSet::new();
        let paths: Vec<_> = paths
            .into_iter()
            .map(PathBuf::from)
            .filter(|p| seen.insert(key(p)))
            .collect();
        let paths: Vec<_> = paths
            .into_iter()
            .filter(|p| !p.ancestors().skip(1).any(|a| seen.contains(&key(a))))
            .collect();
        self.p.total = paths.len();
        self.emit("planning");
        let mut sizes = Vec::new();
        for path in &paths {
            let mut bytes = 0;
            if action != "trash" && action != "link" && validate_path(path).is_ok() {
                for entry in tree(path) {
                    if self.step(0).is_err() {
                        break;
                    }
                    let Ok(e) = entry else {
                        break;
                    };
                    if e.file_type().is_file() {
                        bytes += e.metadata().map_or(0, |m| m.len());
                    }
                }
            }
            self.p.total_bytes += bytes;
            sizes.push(bytes);
        }
        let mut offset = 0;
        while !self.try_batch(&paths[offset..], dest, action)? {
            let processed = self.report.completed.len() + self.report.failed.len();
            if processed == offset {
                break;
            }
            offset = processed;
            if self.store.settled().is_err() {
                self.report
                    .pending
                    .extend(paths[offset..].iter().map(|p| p.display().to_string()));
                capture.finish(&mut *self.store.lock()?);
                self.emit("done");
                return Ok(self.report);
            }
            if self.step(0).is_err() {
                break;
            }
        }
        if self.report.cancelled
            || self.report.completed.len() + self.report.failed.len() == paths.len()
        {
            capture.finish(&mut *self.store.lock()?);
            self.emit("done");
            return Ok(self.report);
        }
        {
            let lib = self.store.wait_for_writer()?;
            if action != "trash" {
                lib.sync.check_path(dest)?;
            }
            for p in &paths[offset..] {
                lib.sync.check_path(p)?;
            }
        }
        for (i, path) in paths.iter().enumerate().skip(offset) {
            self.p.source = path.display().to_string();
            self.p.destination = dest.display().to_string();
            self.p.item_bytes = 0;
            self.p.item_total = sizes[i];
            self.emit("running");
            let previous = undo::checkpoint();
            let outcome = self
                .step(0)
                .and_then(|_| {
                    if action == "trash" {
                        self.trash(path)
                    } else {
                        self.one(path, dest, action, path.parent().context("無法搬移根目錄")?)
                    }
                })
                .and_then(|result| {
                    self.store.lock()?.flush()?;
                    Ok(result)
                });
            match outcome {
                Ok(Some(target)) => {
                    self.report.completed.push(Done {
                        source: path.display().to_string(),
                        destination: target.display().to_string(),
                    });
                    self.p.completed += 1;
                    self.p.bytes += self.p.item_total.saturating_sub(self.p.item_bytes);
                    self.p.item_bytes = self.p.item_total;
                    crate::platform::changed();
                }
                Ok(None) => self.report.skipped.push(path.display().to_string()),
                Err(e) => {
                    let undo = undo::rollback(&mut *self.store.lock()?, previous);
                    let cancelled = self.shared.0.lock().unwrap().cancelled;
                    if !cancelled || undo.is_err() {
                        let error = match undo {
                            Ok(()) => format!("{e:#}"),
                            Err(problem) => format!(
                                "{e:#}，未完整還原，請檢查來源及 {}：{problem:#}",
                                self.p.destination
                            ),
                        };
                        self.report.failed.push(Failure {
                            path: path.display().to_string(),
                            error,
                        });
                    }
                    if cancelled {
                        self.report.cancelled = true;
                        self.report
                            .pending
                            .extend(paths[i..].iter().map(|p| p.display().to_string()));
                        break;
                    }
                }
            }
        }
        capture.finish(&mut *self.store.lock()?);
        self.emit("done");
        Ok(self.report)
    }
    fn trash(&self, path: &Path) -> Result<Option<PathBuf>> {
        validate_path(path)?;
        let directory = plain(path)?.is_dir();
        if directory {
            let policy = self.store.lock()?.policy.clone();
            undo::stamp(path)?.require_write(&policy, path)?;
        } else {
            let doc = storage::read_metadata(path.parent().context("無效路徑")?)?;
            check_file_removal(&*self.store.lock()?, path, &doc)?;
        }
        undo::recycled(path)?;
        let mut lib = self.store.lock()?;
        if !directory {
            super::external::forget(&mut lib, path)?;
        }
        remove_rows(&mut lib, path);
        let prefix = key(path);
        let old_count = lib.history.len();
        lib.history.retain(|k, _| !within(k, &prefix));
        if lib.history.len() != old_count {
            lib.save_history()?;
        }
        Ok(Some(PathBuf::new()))
    }
}

fn remove_rows(lib: &mut Library, path: &Path) {
    let prefix = key(path);
    if lib.scanning {
        lib.touched.insert(prefix.clone());
    }
    lib.rows.retain(|k, _| !within(k, &prefix));
    lib.dirty = true;
    lib.revision += 1;
}
fn transfer_counts(lib: &mut Library, from: &Path, to: &Path, moving: bool) -> Result<()> {
    let (src, dst) = (key(from), key(to));
    let mut next = lib.history.clone();
    next.retain(|k, _| !within(k, &dst) && (!moving || !within(k, &src)));
    for (path, count) in &lib.history {
        if within(path, &src) {
            next.insert(format!("{}{}", dst, &path[src.len()..]), *count);
        }
    }
    if next != lib.history {
        storage::atomic_json(&lib.root.join("history.json"), &next)?;
        lib.history = next;
    }
    Ok(())
}

#[tauri::command]
pub async fn transfer_files(
    paths: Vec<String>,
    destination: String,
    action: String,
    conflict: Option<String>,
    job_id: String,
    app: tauri::AppHandle,
) -> Result<TransferReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _exclusive = exclusive().map_err(|e| e.to_string())?;
        let store = app.state::<Store>();
        let job = Job::new(
            &store,
            Some(&app),
            job_id.clone(),
            conflict.unwrap_or_else(|| "ask".into()),
        );
        *ACTIVE.lock().map_err(|_| "傳輸狀態無法使用")? = Some((job_id, job.shared.clone()));
        let _register = Registration;
        job.run(paths, Path::new(&destination), &action)
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn trash_items(
    paths: Vec<String>,
    app: tauri::AppHandle,
) -> Result<TransferReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _exclusive = exclusive().map_err(|e| e.to_string())?;
        let store = app.state::<Store>();
        Job::new(&store, None, "trash".into(), "skip".into())
            .run(paths, Path::new(""), "trash")
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn create_folder(
    parent: String,
    name: String,
    store: State<'_, Store>,
) -> Result<String, String> {
    let _guard = exclusive().map_err(|e| e.to_string())?;
    store.run(|_| {
        ensure!(storage::valid_name(&name), "資料夾名稱無效");
        let path = Path::new(&parent).join(name);
        validate_path(&path)?;
        fs::create_dir(&path)?;
        undo::created(&path, undo::stamp(&path)?);
        Ok(path.display().to_string())
    })
}
