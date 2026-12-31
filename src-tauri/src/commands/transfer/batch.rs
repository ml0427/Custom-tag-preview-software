//! Same-volume regular-file moves. Persist the intent before the first rename.
//! The in-process view changes immediately. One worker publishes each directory
//! once, then the rebuildable index. An interrupted publish is idempotent.
use super::*;
use crate::storage::{atomic_json, read_metadata, Entry, Metadata};
use serde::Deserialize;
use std::collections::BTreeMap;

const LOG: &str = "pending-moves-v1.json";

#[derive(Clone, Serialize, Default)]
pub struct SyncStatus {
    pending: bool,
    error: Option<String>,
    revision: u64,
}

#[derive(Default)]
pub(crate) struct TagSync {
    status: SyncStatus,
    work: Option<Work>,
    writing: bool,
    #[cfg(test)]
    hold: bool,
}
impl TagSync {
    pub(crate) fn busy(&self) -> bool {
        self.status.pending
    }
    pub(crate) fn blocked(&self) -> bool {
        self.busy() || self.status.error.is_some()
    }
    pub(crate) fn view(&self, dir: &Path) -> Option<&Metadata> {
        self.work.as_ref()?.docs.get(&key(dir))
    }
    // A recoverable conflict must not freeze unrelated folders. Keep the
    // affected parents and their ancestor moves protected until retry succeeds.
    pub(crate) fn check_path(&self, path: &Path) -> Result<()> {
        if let Some(error) = &self.status.error {
            let p = key(path);
            let parent = path.parent().map(key);
            if let Some(work) = &self.work {
                if work
                    .log
                    .dirs
                    .keys()
                    .all(|k| !within(k, &p) && parent.as_ref() != Some(k))
                {
                    return Ok(());
                }
            }
            bail!("此位置有未完成的標籤搬移，請先重試：{error}");
        }
        Ok(())
    }
    fn notify(&mut self, app: Option<&tauri::AppHandle>, pending: bool, error: Option<String>) {
        self.status = SyncStatus {
            pending,
            error,
            revision: self.status.revision + 1,
        };
        if let Some(a) = app {
            let _ = a.emit("tag-sync-status", &self.status);
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Identity {
    volume: u64,
    file: u64,
    size: u64,
    modified: std::time::SystemTime,
}
fn identity(path: &Path) -> Result<Identity> {
    let m = plain(path)?;
    ensure!(m.is_file(), "非普通檔案");
    #[cfg(windows)]
    let (volume, file) = {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows::Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::{
                GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_READ_ATTRIBUTES,
            },
        };
        let f = fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .open(path)?;
        let mut v = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: f owns a live handle for the duration of the call.
        unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut v)? };
        (
            u64::from(v.dwVolumeSerialNumber),
            u64::from(v.nFileIndexHigh) << 32 | u64::from(v.nFileIndexLow),
        )
    };
    #[cfg(not(windows))]
    let (volume, file) = {
        use std::os::unix::fs::MetadataExt;
        (m.dev(), m.ino())
    };
    ensure!(file != 0, "無法辨認檔案");
    Ok(Identity {
        volume,
        file,
        size: m.len(),
        modified: m.modified()?,
    })
}

#[derive(Clone, Serialize, Deserialize)]
struct Folder {
    path: PathBuf,
    before: Metadata,
}
#[derive(Clone, Serialize, Deserialize)]
struct Move {
    from: PathBuf,
    to: PathBuf,
    id: Identity,
    entry: Entry,
    evaluated: bool,
    groups: crate::commands::GroupHits,
    count: Option<i64>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    dirs: BTreeMap<String, Folder>,
    moves: Vec<Move>,
    // Only the tail of the latest submission may need outcome inference.
    confirmed: usize,
}
#[derive(Clone, Default)]
struct Work {
    log: Journal,
    docs: BTreeMap<String, Metadata>,
    touched: BTreeSet<String>,
}
fn equal(a: &Metadata, b: &Metadata) -> Result<bool> {
    Ok(serde_json::to_vec(a)? == serde_json::to_vec(b)?)
}
impl Work {
    fn include(&mut self, dir: &Path) -> Result<()> {
        let k = key(dir);
        if !self.docs.contains_key(&k) {
            let before = read_metadata(dir)?;
            self.docs.insert(k.clone(), before.clone());
            self.log.dirs.insert(
                k,
                Folder {
                    path: dir.to_owned(),
                    before,
                },
            );
        }
        Ok(())
    }
    fn apply(&mut self, m: &Move) -> Result<()> {
        let src = self
            .docs
            .get_mut(&key(m.from.parent().context("來源路徑錯誤")?))
            .context("遺失來源資料夾")?;
        let old = src.resolve_name(&m.from)?;
        let removed = src.files.remove(&old).is_some() | src.evaluated.remove(&old);
        if removed {
            self.touched.insert(key(m.from.parent().unwrap()));
        }
        if m.evaluated || m.entry.meaningful() {
            self.touched.insert(key(m.to.parent().unwrap()));
        }
        let dst = self
            .docs
            .get_mut(&key(m.to.parent().context("目的路徑錯誤")?))
            .context("遺失目的資料夾")?;
        let name = file_name(&m.to)?;
        if m.entry.meaningful() {
            dst.files.insert(name.clone(), m.entry.clone());
        }
        if m.evaluated {
            dst.evaluated.insert(name);
        }
        Ok(())
    }
    fn check_files(&self) -> Result<()> {
        let mut locations = BTreeMap::new();
        for m in &self.log.moves {
            locations.insert(key(&m.from), (&m.from, None));
            locations.insert(key(&m.to), (&m.to, Some(&m.id)));
        }
        for (_, (p, id)) in locations {
            let valid = match id {
                Some(i) => identity(p).as_ref().is_ok_and(|a| a == i),
                None => !p.try_exists()?,
            };
            ensure!(valid, "搬移後檔案有異動，已保留待同步紀錄：{}", p.display());
        }
        Ok(())
    }
    fn recover(root: &Path) -> Result<Self> {
        let mut log =
            storage::load_json::<Journal>(&root.join(LOG))?.context("找不到待同步紀錄")?;
        ensure!(log.confirmed <= log.moves.len(), "待同步紀錄不完整");
        for (k, d) in &log.dirs {
            ensure!(
                d.path.is_absolute() && key(&d.path) == *k && plain(&d.path)?.is_dir(),
                "待同步目錄無效"
            );
        }
        let mut work = Self {
            docs: log
                .dirs
                .iter()
                .map(|(k, d)| (k.clone(), d.before.clone()))
                .collect(),
            ..Default::default()
        };
        let mut done = Vec::new();
        for (n, m) in log.moves.into_iter().enumerate() {
            validate_path(&m.from)?;
            validate_path(&m.to)?;
            ensure!(
                file_name(&m.from)? == file_name(&m.to)? && key(&m.from) != key(&m.to),
                "無效的搬移路徑"
            );
            if n >= log.confirmed {
                match (m.from.try_exists()?, m.to.try_exists()?) {
                    (true, false) if identity(&m.from)? == m.id => continue,
                    (false, true) if identity(&m.to)? == m.id => {}
                    _ => bail!("無法確認搬移結果，已保留紀錄：{}", m.from.display()),
                }
            }
            work.apply(&m)?;
            done.push(m);
        }
        log.moves = done;
        work.log = log;
        work.check_files()?;
        Ok(work)
    }
    fn install(&self, lib: &mut Library) -> Result<()> {
        let mut groups = crate::commands::GroupHits::new();
        let mut history = lib.history.clone();
        for m in &self.log.moves {
            groups.extend(m.groups.iter().cloned());
            // Replaying an already applied A→B, C→A must not move C's count to B.
            history.remove(&key(&m.from));
            history.remove(&key(&m.to));
            if let Some(n) = m.count {
                history.insert(key(&m.to), n);
            }
        }
        for (k, doc) in &self.docs {
            let d = &self.log.dirs[k];
            if self.touched.contains(k) {
                lib.policy.require_write(&d.path)?;
                lib.ingest(&d.path, doc)?;
            }
        }
        lib.ensure_tags()?;
        crate::commands::assign_groups(lib, groups)?;
        if history != lib.history {
            atomic_json(&lib.root.join("history.json"), &history)?;
            lib.history = history;
        }
        Ok(())
    }
    fn verify(&self, dirs: &BTreeSet<String>) -> Result<()> {
        self.check_files()?;
        for k in self.touched.intersection(dirs) {
            let dir = &self.log.dirs[k].path;
            ensure!(
                dir.join(".ctp/metadata.json").try_exists()?
                    && equal(&read_metadata(dir)?, &self.docs[k])?,
                "同步期間標籤檔已變更，已保留搬移紀錄：{}",
                dir.display()
            );
        }
        Ok(())
    }
    fn publish(&self, policy: &crate::policy::FolderPolicy) -> Result<()> {
        self.check_files()?;
        let mut writes = Vec::new();
        let targets: BTreeSet<_> = self
            .log
            .moves
            .iter()
            .filter_map(|m| m.to.parent().map(key))
            .collect();
        for (k, doc) in &self.docs {
            let d = &self.log.dirs[k];
            if !self.touched.contains(k) {
                continue;
            }
            policy.require_write(&d.path)?;
            let now = read_metadata(&d.path)?;
            if equal(&now, doc)? && d.path.join(".ctp/metadata.json").try_exists()? {
                continue;
            }
            ensure!(
                equal(&now, &d.before)?,
                "標籤檔已由其他程式修改，已暫停同步：{}",
                d.path.display()
            );
            writes.push((!targets.contains(k), d, doc));
        }
        // Publish destination records before removing source records.
        writes.sort_by_key(|w| w.0);
        let mut checked = false;
        for (source, d, doc) in writes {
            if source && !checked {
                self.verify(&targets)?;
                checked = true;
            }
            let target = storage::ensure_ctp(&d.path)?.join("metadata.json");
            ensure!(
                equal(&read_metadata(&d.path)?, &d.before)?,
                "標籤檔已變更：{}",
                d.path.display()
            );
            atomic_json(&target, doc)?;
        }
        Ok(())
    }
}

impl Store {
    // Never wait on the I/O thread while holding the library mutex.
    pub(crate) fn wait_for_writer(&self) -> Result<MutexGuard<'_, Library>> {
        let mut lib = self.lock()?;
        while lib.sync.busy() {
            lib = self
                .ready
                .wait(lib)
                .map_err(|_| anyhow!("等待標籤同步失敗"))?;
        }
        Ok(lib)
    }
    pub(crate) fn settled(&self) -> Result<MutexGuard<'_, Library>> {
        let lib = self.wait_for_writer()?;
        if let Some(e) = &lib.sync.status.error {
            bail!("請先重試標籤同步：{e}");
        }
        Ok(lib)
    }
    fn queue(&self, lib: &mut Library, app: Option<&tauri::AppHandle>) {
        if lib.sync.busy() {
            return;
        }
        lib.sync.notify(app, true, None);
        #[cfg(test)]
        if lib.sync.hold {
            return;
        }
        let generation = lib.sync.status.revision;
        let worker = self.clone();
        let handle = app.cloned();
        if let Err(e) = std::thread::Builder::new()
            .name("tag-sync".into())
            .spawn(move || {
                // Coalesce rapid consecutive moves that reach the queue together.
                std::thread::sleep(Duration::from_millis(20));
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    worker.publish_pending(generation)
                }))
                .unwrap_or_else(|_| Err(anyhow!("背景同步意外中斷")));
                if let Ok(mut l) = worker.lock() {
                    if l.sync.status.revision != generation {
                        return;
                    }
                    l.sync.writing = false;
                    if result.is_ok() {
                        l.sync.work = None;
                    }
                    l.sync.notify(
                        handle.as_ref(),
                        false,
                        result.err().map(|e| format!("{e:#}")),
                    );
                    worker.ready.notify_all();
                }
            })
        {
            lib.sync.notify(app, false, Some(e.to_string()));
            self.ready.notify_all();
        }
    }
    fn publish_pending(&self, generation: u64) -> Result<()> {
        let (work, root, policy, revision, index) = {
            let mut lib = self.lock()?;
            if !lib.sync.busy() || lib.sync.status.revision != generation {
                return Ok(());
            }
            lib.sync.writing = true;
            let work = lib.sync.work.clone().context("沒有待同步資料")?;
            (
                work,
                lib.root.clone(),
                lib.policy.clone(),
                lib.revision,
                lib.index_snapshot(),
            )
        };
        work.publish(&policy)?;
        if let Some(data) = index {
            atomic_json(&root.join("search.index"), &data)?;
        }
        work.verify(&work.touched)?;
        let mut lib = self.lock()?;
        if lib.revision == revision {
            lib.dirty = false;
        } else if let Some(data) = lib.index_snapshot() {
            atomic_json(&root.join("search.index"), &data)?;
            lib.dirty = false;
        }
        fs::remove_file(root.join(LOG)).context("清除已完成的標籤同步紀錄失敗")?;
        if let Some(tx) = &lib.fingerprint_queue {
            for (k, d) in &work.docs {
                if d.files
                    .values()
                    .any(|e| e.fingerprint.is_none() && e.size.is_some())
                {
                    let _ = tx.send(work.log.dirs[k].path.clone());
                }
            }
        }
        Ok(())
    }
    pub(crate) fn recover_moves(&self, app: Option<&tauri::AppHandle>) -> Result<()> {
        let mut lib = self.lock()?;
        if lib.sync.busy() {
            return Ok(());
        }
        let result = (|| -> Result<()> {
            if lib.sync.work.is_none() {
                if !lib.root.join(LOG).try_exists()? && !lib.sync.blocked() {
                    return Ok(());
                }
                let work = Work::recover(&lib.root)?;
                lib.sync.work = Some(work);
            }
            let work = lib.sync.work.clone().unwrap();
            work.check_files()?;
            work.install(&mut lib)?;
            self.queue(&mut lib, app);
            Ok(())
        })();
        if let Err(e) = &result {
            lib.sync.notify(app, false, Some(format!("{e:#}")));
        }
        result
    }
}

#[tauri::command]
pub async fn tag_sync_status(store: State<'_, Store>) -> Result<SyncStatus, String> {
    Ok(store.lock().map_err(|e| e.to_string())?.sync.status.clone())
}
#[tauri::command]
pub async fn retry_tag_sync(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = exclusive().map_err(|e| e.to_string())?;
        app.state::<Store>()
            .recover_moves(Some(&app))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

// Any ineligible item sends the entire request through the existing conflict,
// directory and cross-volume implementation, before the first mutation.
fn prepare(lib: &Library, paths: &[PathBuf], dest: &Path) -> Result<Option<Work>> {
    if lib.scanning || !lib.policy.writable(dest) || paths.is_empty() {
        return Ok(None);
    }
    let mut work = lib.sync.work.clone().unwrap_or_default();
    let mut outputs = BTreeSet::new();
    work.include(dest)?;
    let target = &key(dest);
    let managed = lib.policy.managed(dest);
    let evaluated =
        managed && crate::commands::folder_rule_presets::effective(lib, dest)?.is_some();
    if !evaluated && work.log.moves.is_empty() {
        let sources: BTreeSet<_> = paths.iter().filter_map(|p| p.parent()).collect();
        if sources
            .iter()
            .all(|dir| matches!(dir.join(".ctp/metadata.json").try_exists(), Ok(false)))
        {
            return Ok(None);
        }
    }
    let mut changes = false;
    work.log.confirmed = work.log.moves.len();
    for p in paths {
        validate_path(p)?;
        let par = p.parent().context("來源無效")?;
        let info = plain(p)?;
        let to = dest.join(file_name(p)?);
        validate_path(&to)?;
        if !info.is_file()
            || !same_volume(p, dest)?
            || key(par) == *target
            || to.try_exists()?
            || !outputs.insert(key(&to))
            || lib.rows.contains_key(&key(&to))
        {
            return Ok(None);
        }
        let name = work.docs[target].resolve_name(&to)?;
        if work.docs[target].files.contains_key(&name)
            || work.docs[target].evaluated.contains(&name)
        {
            return Ok(None);
        }
        work.include(par)?;
        let src = &work.docs[&key(par)];
        check_file_removal(lib, p, src)?;
        let old = src.resolve_name(p)?;
        let mut entry = src.files.get(&old).cloned().unwrap_or_default();
        if evaluated {
            changes = true;
        }
        let (extra, groups) = if evaluated {
            crate::commands::destination_tags(lib, &to)?
        } else {
            Default::default()
        };
        entry.tags.extend(extra);
        entry.tags.sort();
        entry.tags.dedup();
        entry.stamp(&info);
        changes |= entry.meaningful() || src.evaluated.contains(&old);
        work.log.moves.push(Move {
            from: p.clone(),
            to,
            id: identity(p)?,
            entry,
            evaluated,
            groups,
            count: lib.history.get(&key(p)).copied(),
        });
    }
    Ok(changes.then_some(work))
}

impl Job<'_> {
    pub(super) fn try_batch(
        &mut self,
        paths: &[PathBuf],
        dest: &Path,
        action: &str,
    ) -> Result<bool> {
        if !matches!(action, "move" | "auto") {
            return Ok(false);
        }
        #[cfg(test)]
        if self.force_cross_volume {
            return Ok(false);
        }
        let store = self.store;
        let mut lib = store.lock()?;
        if lib.sync.writing {
            drop(lib);
            lib = store.settled()?;
        }
        if lib.sync.status.error.is_some() {
            return Ok(false);
        }
        let Ok(Some(mut work)) = prepare(&lib, paths, dest) else {
            return Ok(false);
        };
        let mut before = BTreeMap::new();
        for (k, doc) in &work.docs {
            let dir = &work.log.dirs[k].path;
            let file = dir.join(".ctp/metadata.json");
            let old = if work.touched.contains(k) {
                Some((file, Some(serde_json::to_vec(doc)?)))
            } else {
                undo::before_json(&file)?
            };
            before.insert(k.clone(), (old, serde_json::to_vec(doc)?));
        }
        // WAL contains both the last confirmed chain and this request's intentions.
        atomic_json(&lib.root.join(LOG), &work.log).context("無法儲存搬移紀錄，尚未移動檔案")?;
        let planned = work.log.moves.split_off(work.log.confirmed);
        let managed = lib.policy.managed(dest);
        let mut paused = false;
        for (i, m) in planned.into_iter().enumerate() {
            self.p.source = m.from.display().to_string();
            self.p.destination = m.to.display().to_string();
            self.p.item_bytes = 0;
            self.p.item_total = m.id.size;
            self.emit("running");
            let control = self.shared.0.lock().unwrap();
            // Finish this fragment before waiting. Do not park the library lock.
            if control.paused && !control.cancelled {
                paused = true;
                break;
            }
            if control.cancelled {
                self.report.cancelled = true;
                self.report
                    .pending
                    .extend(paths[i..].iter().map(|p| p.display().to_string()));
                break;
            }
            drop(control);
            let outcome = (|| -> Result<()> {
                let mark = undo::stamp(&m.from)?;
                let thumb = if managed {
                    crate::thumbnail_cache::take_copy(&m.from, m.entry.cover.as_deref())
                } else {
                    None
                };
                ensure!(identity(&m.from)? == m.id, "來源已變更");
                undo::rename_no_replace(&m.from, &m.to)?;
                undo::renamed(&m.from, &m.to, mark);
                if managed {
                    if let Err(e) = crate::thumbnail_cache::put_copy(
                        &m.to,
                        m.entry.cover.as_deref(),
                        thumb.as_deref(),
                    ) {
                        log::warn!("縮圖快取待重建：{e:#}");
                    }
                }
                Ok(())
            })();
            if let Err(e) = outcome {
                self.report.failed.push(Failure {
                    path: self.p.source.clone(),
                    error: format!("{e:#}"),
                });
                continue;
            }
            work.apply(&m)?;
            self.p.completed += 1;
            self.p.bytes += m.id.size;
            #[cfg(test)]
            if self.cancel_after.is_some_and(|n| self.p.bytes >= n) {
                self.shared.0.lock().unwrap().cancelled = true;
            }
            self.report.completed.push(Done {
                source: self.p.source.clone(),
                destination: self.p.destination.clone(),
            });
            work.log.moves.push(m);
        }
        for (k, (old, bytes)) in before {
            let next = serde_json::to_vec(&work.docs[&k])?;
            if bytes != next {
                undo::after_json(old, next);
            }
        }
        let installed = work.install(&mut lib);
        lib.sync.work = Some(work);
        match installed {
            Err(e) => {
                lib.sync.notify(self.app, false, Some(format!("{e:#}")));
                store.ready.notify_all();
            }
            Ok(()) => store.queue(&mut lib, self.app),
        }
        Ok(!paused)
    }
}

#[cfg(test)]
mod tests;
