//! Portable folder records are authoritative. Global search can always be rebuilt.
use crate::models::{FolderRulePreset, Item, ItemType, Tag, TagRule};
use anyhow::{anyhow, ensure, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Mutex, MutexGuard},
    time::UNIX_EPOCH,
};

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub tags: Vec<String>,
    // Accept v1 documents without exposing or serializing their retired field.
    #[serde(
        default,
        rename = "note",
        skip_serializing,
        deserialize_with = "discard_legacy_text"
    )]
    pub retired: (),
    pub cover: Option<String>,
    pub size: Option<i64>,
    pub mtime: Option<i64>,
    pub fingerprint: Option<String>,
    pub category: Option<String>,
}
fn discard_legacy_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    serde::de::IgnoredAny::deserialize(d).map(|_| ())
}
impl Entry {
    pub fn meaningful(&self) -> bool {
        !self.tags.is_empty() || self.cover.is_some() || self.category.is_some()
    }
    pub fn stamp(&mut self, meta: &fs::Metadata) {
        self.size = Some(meta.len() as i64);
        self.mtime = modified(meta);
    }
}
pub fn modified(meta: &fs::Metadata) -> Option<i64> {
    Some(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs() as i64,
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metadata {
    pub version: u32,
    pub folder: Entry,
    pub files: BTreeMap<String, Entry>,
    #[serde(default)]
    pub preset: Option<FolderRulePreset>,
    #[serde(default)]
    pub evaluated: BTreeSet<String>,
}
impl Metadata {
    // An ID from search may still use the spelling from before a case-only rename.
    pub fn resolve_name(&self, path: &Path) -> Result<String> {
        let name = file_name(path)?;
        #[cfg(windows)]
        if !self.files.contains_key(&name) && !self.evaluated.contains(&name) {
            let folded = name.to_lowercase();
            if let Some(actual) = self
                .files
                .keys()
                .chain(&self.evaluated)
                .find(|n| n.to_lowercase() == folded)
            {
                return Ok(actual.clone());
            }
        }
        Ok(name)
    }
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            version: 1,
            folder: Entry::default(),
            files: BTreeMap::new(),
            preset: None,
            evaluated: BTreeSet::new(),
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub types: Vec<ItemType>,
    pub legacy: Vec<TagRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Indexed {
    pub path: PathBuf,
    pub folder: bool,
    pub entry: Entry,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct IndexFile {
    version: u32,
    partial: bool,
    rows: Vec<Indexed>,
}

pub fn key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}
pub fn within(k: &str, root: &str) -> bool {
    k == root
        || k.strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && !name.ends_with(['.', ' '])
        && !name.eq_ignore_ascii_case(".ctp")
        && !name
            .chars()
            .any(|ch| ch.is_control() || "\\/<>:\"|?*".contains(ch))
}
pub fn file_name(p: &Path) -> Result<String> {
    let name = p.file_name().and_then(|n| n.to_str()).context("檔名無效")?;
    ensure!(valid_name(name), "不支援的檔名 {name}");
    Ok(name.to_owned())
}
pub(crate) fn plain(path: &Path, dir: bool) -> Result<bool> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "不會透過重新解析點寫入 {}",
            path.display()
        );
    }
    ensure!(
        if dir { m.is_dir() } else { m.is_file() },
        "名稱衝突 {}",
        path.display()
    );
    Ok(true)
}
pub fn ensure_ctp(dir: &Path) -> Result<PathBuf> {
    ensure!(dir.is_dir(), "資料夾無法存取 {}", dir.display());
    let c = dir.join(".ctp");
    if !plain(&c, true)? {
        match fs::create_dir(&c) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                ensure!(plain(&c, true)?, "無法建立 .ctp");
            }
            Err(e) => return Err(e.into()),
            _ => {}
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "kernel32")]
            extern "system" {
                fn SetFileAttributesW(name: *const u16, flags: u32) -> i32;
            }
            let wide: Vec<u16> = fs::canonicalize(&c)?
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            // SAFETY: wide is NUL-terminated and lives through this call.
            if unsafe { SetFileAttributesW(wide.as_ptr(), 2) } == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
    }
    if !plain(&c.join("metadata.json"), false)? && !plain(&c.join("thumbnails"), true)? {
        for child in fs::read_dir(&c)? {
            let name = child?.file_name();
            ensure!(
                matches!(name.to_str(), Some("metadata.json" | "thumbnails"))
                    || name.to_string_lossy().starts_with(".ctp-tmp-"),
                "已有其他程式建立的 .ctp 目錄 {}",
                c.display()
            );
        }
    }
    plain(&c.join("thumbnails"), true)?;
    Ok(c)
}
// tempfile passes paths directly to Win32. Use the extended-length form for
// both sides of the rename, including when the target does not exist yet.
pub fn write_target(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().context("無效路徑")?;
    #[cfg(windows)]
    let parent = fs::canonicalize(parent)?;
    Ok(parent.join(path.file_name().context("無效檔名")?))
}
pub fn atomic_json<T: Serialize + DeserializeOwned>(path: &Path, value: &T) -> Result<()> {
    let recorded = crate::commands::undo::before_json(path)?;
    let path = write_target(path)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".ctp-tmp-")
        .tempfile_in(path.parent().context("無效路徑")?)?;
    // Batch the JSON writer's small tokens into one file write.
    let encoded = serde_json::to_vec(value)?;
    tmp.write_all(&encoded)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    let bytes = fs::read(tmp.path())?;
    let _: T = serde_json::from_slice(&bytes)?;
    ensure!(bytes == encoded, "暫存檔驗證失敗");
    tmp.persist(&path)
        .map_err(|e| e.error)
        .with_context(|| format!("無法替換 {}", path.display()))?;
    crate::commands::undo::after_json(recorded, bytes);
    Ok(())
}
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    if !plain(path, false)? {
        return Ok(None);
    }
    Ok(Some(
        serde_json::from_slice(&fs::read(path)?)
            .with_context(|| format!("無法解析 {}，已保留原檔", path.display()))?,
    ))
}
fn validate(m: &Metadata) -> Result<()> {
    ensure!(m.version == 1, "不支援的資料版本 {}", m.version);
    ensure!(
        m.files.keys().chain(&m.evaluated).all(|n| valid_name(n)),
        "資料含無效的相對檔名"
    );
    Ok(())
}
pub fn read_metadata(dir: &Path) -> Result<Metadata> {
    let c = dir.join(".ctp");
    if !plain(&c, true)? {
        return Ok(Metadata::default());
    }
    let data = load_json(&c.join("metadata.json"))?.unwrap_or_default();
    validate(&data).with_context(|| format!("讀取失敗 {}", dir.display()))?;
    Ok(data)
}

pub fn read_folder(dir: &Path) -> Result<Metadata> {
    #[allow(unused_mut)]
    let mut data = read_metadata(dir)?;
    #[cfg(windows)]
    if !data.files.is_empty() || !data.evaluated.is_empty() {
        // Windows matches case-insensitively, but the JSON map stores display names.
        let mut names = HashMap::new();
        for item in fs::read_dir(dir)? {
            let name = item?.file_name().to_string_lossy().into_owned();
            let old = names.insert(name.to_lowercase(), name);
            ensure!(
                old.is_none(),
                "目錄含僅大小寫不同的檔案，請先核對 {}",
                dir.display()
            );
        }
        let current = |name: String| names.get(&name.to_lowercase()).cloned().unwrap_or(name);
        let count = data.files.len();
        data.files = data
            .files
            .into_iter()
            .map(|(k, v)| (current(k), v))
            .collect();
        ensure!(
            count == data.files.len(),
            "檔名發生大小寫衝突，保留原標籤檔"
        );
        data.evaluated = data.evaluated.into_iter().map(current).collect();
    }
    Ok(data)
}

pub struct Library {
    pub(crate) sync: crate::commands::TagSync,
    pub policy: crate::policy::FolderPolicy,
    pub(crate) undo: crate::commands::undo::History,
    pub root: PathBuf,
    pub rules: Rules,
    pub tags: Vec<Tag>,
    pub history: BTreeMap<String, i64>,
    pub rows: BTreeMap<String, Indexed>,
    pub status: &'static str,
    paths: HashMap<i64, PathBuf>,
    pub revision: u64,
    pub dirty: bool,
    pub scanning: bool,
    pub touched: BTreeSet<String>,
    pub edited_dirs: BTreeSet<String>,
    pub dismissed: BTreeSet<String>,
    pub fingerprint_queue: Option<std::sync::mpsc::Sender<PathBuf>>,
}
#[derive(Clone)]
pub struct Store {
    inner: std::sync::Arc<Mutex<Library>>,
    pub(crate) ready: std::sync::Arc<std::sync::Condvar>,
    pub cancel: std::sync::Arc<AtomicBool>,
}
impl Store {
    #[cfg(test)]
    pub fn managed_fixture(root: PathBuf) -> Result<Self> {
        Ok(Self {
            inner: Mutex::new(Library::managed_fixture(root)?).into(),
            cancel: AtomicBool::new(false).into(),
            ready: Default::default(),
        })
    }
    pub fn open(root: PathBuf) -> Result<Self> {
        Ok(Self {
            inner: Mutex::new(Library::open(root)?).into(),
            cancel: AtomicBool::new(false).into(),
            ready: Default::default(),
        })
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, Library>> {
        self.inner
            .lock()
            .map_err(|_| anyhow!("資料操作中斷，請重新啟動"))
    }
    pub fn run<T>(&self, f: impl FnOnce(&mut Library) -> Result<T>) -> Result<T, String> {
        self.run_with_history(true, f)
    }
    pub fn browse<T>(&self, f: impl FnOnce(&mut Library) -> Result<T>) -> Result<T, String> {
        self.run_with_history(false, f)
    }
    fn run_with_history<T>(
        &self,
        record: bool,
        f: impl FnOnce(&mut Library) -> Result<T>,
    ) -> Result<T, String> {
        (|| {
            let mut lib = if record {
                self.wait_for_writer()?
            } else {
                self.lock()?
            };
            let capture = crate::commands::undo::begin("編輯", record);
            let result = f(&mut lib);
            let saved = lib.flush();
            capture.finish(&mut lib);
            let out = result?;
            saved.context("資料已變更，索引未儲存，請重建")?;
            Ok(out)
        })()
        .map_err(|e: anyhow::Error| format!("{e:#}"))
    }
}
impl Library {
    #[cfg(test)]
    pub fn managed_fixture(root: PathBuf) -> Result<Self> {
        let mut lib = Self::open(root)?;
        lib.policy = crate::policy::FolderPolicy::managed_fixture(&lib.root);
        Ok(lib)
    }
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        let tags: Vec<Tag> = load_json(&root.join("tags.json"))?.unwrap_or_default();
        let history = load_json(&root.join("history.json"))?.unwrap_or_default();
        let rules =
            load_json(&root.join("rules.json"))?.unwrap_or_else(crate::commands::default_rules);
        let mut lib = Self {
            sync: Default::default(),
            policy: crate::policy::FolderPolicy::open(&root),
            undo: Default::default(),
            root,
            tags,
            history,
            rules,
            rows: BTreeMap::new(),
            status: "ok",
            paths: HashMap::new(),
            revision: 0,
            dirty: false,
            scanning: false,
            touched: BTreeSet::new(),
            edited_dirs: BTreeSet::new(),
            dismissed: BTreeSet::new(),
            fingerprint_queue: None,
        };
        if !lib.root.join("rules.json").exists() {
            lib.save_rules()?;
        }
        match load_json::<IndexFile>(&lib.root.join("search.index")) {
            Ok(Some(i))
                if i.version == 1
                    && i.rows
                        .iter()
                        .all(|r| r.path.is_absolute() && r.entry.meaningful()) =>
            {
                if i.partial {
                    lib.status = "partial";
                }
                for row in i.rows {
                    lib.register(&row.path);
                    lib.rows.insert(key(&row.path), row);
                }
                lib.ensure_tags()?;
            }
            Ok(None) if lib.tags.is_empty() => {}
            _ => lib.status = "damaged",
        }
        Ok(lib)
    }
    pub fn read(&self, dir: &Path) -> Result<Metadata> {
        if let Some(doc) = self.sync.view(dir) {
            return Ok(doc.clone());
        }
        read_folder(dir)
    }
    pub fn save_rules(&self) -> Result<()> {
        atomic_json(&self.root.join("rules.json"), &self.rules)
    }
    pub fn save_history(&self) -> Result<()> {
        atomic_json(&self.root.join("history.json"), &self.history)
    }
    pub fn save_tags(&self) -> Result<()> {
        atomic_json(&self.root.join("tags.json"), &self.tags)
    }
    pub(crate) fn index_snapshot(&self) -> Option<IndexFile> {
        (self.dirty && self.status != "damaged").then(|| IndexFile {
            version: 1,
            partial: self.status != "ok",
            rows: self.rows.values().cloned().collect(),
        })
    }
    pub fn flush(&mut self) -> Result<()> {
        if self.sync.busy() {
            return Ok(());
        }
        if let Some(data) = self.index_snapshot() {
            if let Err(e) = atomic_json(&self.root.join("search.index"), &data) {
                self.status = "partial";
                return Err(e);
            }
            self.dirty = false;
        }
        Ok(())
    }
    pub fn path(&self, id: i64) -> Result<PathBuf> {
        self.paths
            .get(&id)
            .cloned()
            .context("項目已失效，請重新整理")
    }
    pub fn register(&mut self, p: &Path) -> i64 {
        // JavaScript safe integer. Collisions are resolved inside this session.
        use std::hash::{Hash, Hasher};
        let k = key(p);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        k.hash(&mut h);
        let mut id = (h.finish() & 0xfffffffffffff) as i64 + 1;
        while self.paths.get(&id).is_some_and(|other| key(other) != k) {
            id += 1;
        }
        self.paths.insert(id, p.to_owned());
        id
    }
    pub fn next_tag_id(&self) -> Result<i64> {
        let mut id = 0;
        while id == 0 || self.tags.iter().any(|t| t.id == id) {
            let mut h = std::hash::RandomState::new().build_hasher();
            use std::hash::{BuildHasher, Hasher};
            h.write_usize(self.tags.len());
            id = (h.finish() & 0xFFFFFFFFFFFFF) as i64;
        }
        Ok(id)
    }
    pub fn ensure_tags(&mut self) -> Result<()> {
        let mut names: BTreeSet<String> = self.tags.iter().map(|t| t.name.clone()).collect();

        let before = self.tags.len();
        for row in self.rows.values() {
            for name in &row.entry.tags {
                if names.insert(name.clone()) {
                    let id = self.next_tag_id()?;
                    self.tags.push(Tag {
                        id,
                        name: name.clone(),
                    });
                }
            }
        }
        if before != self.tags.len() {
            self.save_tags()?;
        }
        Ok(())
    }
    pub fn ingest(&mut self, dir: &Path, m: &Metadata) -> Result<()> {
        let k = key(dir);
        let mut next = Vec::new();
        if m.folder.meaningful() {
            next.push(Indexed {
                path: dir.into(),
                folder: true,
                entry: m.folder.clone(),
            });
        }
        for (name, entry) in &m.files {
            if entry.meaningful() {
                next.push(Indexed {
                    path: dir.join(name),
                    folder: false,
                    entry: entry.clone(),
                });
            }
        }
        let mut changed = false;
        let keep: BTreeSet<_> = next.iter().map(|r| key(&r.path)).collect();
        self.rows.retain(|path, r| {
            let remove = if r.folder {
                path == &k
            } else {
                r.path.parent().is_some_and(|p| key(p) == k)
            } && !keep.contains(path);
            changed |= remove;
            !remove
        });
        for row in next {
            let p = key(&row.path);
            if self.rows.get(&p) != Some(&row) {
                self.register(&row.path);
                self.rows.insert(p, row);
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
            self.dirty = true;
            if self.scanning {
                self.edited_dirs.insert(k);
            }
            self.ensure_tags()?;
        }
        Ok(())
    }
    pub fn commit(&mut self, dir: &Path, mut data: Metadata) -> Result<()> {
        self.sync.check_path(dir)?;
        ensure!(
            self.sync.view(dir).is_none(),
            "此資料夾的標籤正在同步，請稍後再試"
        );
        self.policy.require_write(dir)?;
        validate(&data)?;
        for e in data
            .files
            .values_mut()
            .chain(std::iter::once(&mut data.folder))
        {
            e.tags.sort();
            e.tags.dedup();
        }
        data.files.retain(|_, e| e.meaningful());
        let c = ensure_ctp(dir)?;
        let target = c.join("metadata.json");
        if plain(&target, false)? {
            read_folder(dir)?;
        }
        atomic_json(&target, &data)?;
        if self.scanning {
            self.edited_dirs.insert(key(dir));
        }
        if data
            .files
            .values()
            .any(|e| e.fingerprint.is_none() && e.size.is_some())
        {
            if let Some(q) = &self.fingerprint_queue {
                let _ = q.send(dir.into());
            }
        }
        self.ingest(dir, &data)?;
        Ok(())
    }
    pub fn edit(&mut self, path: &Path, f: impl FnOnce(&mut Entry)) -> Result<()> {
        self.try_edit(path, |e| {
            f(e);
            Ok(())
        })
    }
    pub fn try_edit(
        &mut self,
        path: &Path,
        f: impl FnOnce(&mut Entry) -> Result<()>,
    ) -> Result<()> {
        let meta = fs::metadata(path)?;
        let dir = if meta.is_dir() {
            path
        } else {
            path.parent().context("找不到上層資料夾")?
        };
        self.policy.require_write(dir)?;
        let mut data = self.read(dir)?;
        if meta.is_dir() {
            f(&mut data.folder)?;
        } else {
            let name = data.resolve_name(path)?;
            let entry = data.files.entry(name).or_default();
            if entry.size.is_none() {
                entry.stamp(&meta);
            }
            f(entry)?;
        }
        self.commit(dir, data)?;
        self.flush()
    }
    pub fn item(&mut self, p: &Path) -> Result<Item> {
        let meta = fs::metadata(p)?;
        let is_dir = meta.is_dir();
        if is_dir {
            let folder = self.read(p)?.folder;
            return Ok(self.render(p, true, &folder, true));
        }
        let mut data = self.read(p.parent().context("無效路徑")?)?;
        let name = data.resolve_name(p)?;
        let mut e = data.files.remove(&name).unwrap_or_default();
        if e.size.is_none() {
            e.stamp(&meta);
        }
        Ok(self.render(&p.with_file_name(name), false, &e, true))
    }
    pub fn render(&mut self, p: &Path, folder: bool, e: &Entry, exists: bool) -> Item {
        let id = self.register(p);
        let tags = e
            .tags
            .iter()
            .filter_map(|n| self.tags.iter().find(|t| &t.name == n).cloned())
            .collect();
        Item {
            managed: self
                .policy
                .managed(if folder { p } else { p.parent().unwrap_or(p) }),
            id,
            path: p.to_string_lossy().into(),
            item_type: if folder { "folder" } else { "file" }.into(),
            name: p
                .file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into(),
            file_size: e.size,
            file_modified_at: e.mtime,
            cover_cache_path: e.cover.clone(),
            fingerprint: e.fingerprint.clone(),
            category: e.category.clone(),
            exists_on_disk: exists,
            missing_since: None,
            last_seen_at: None,
            open_count: self.history.get(&key(p)).copied().unwrap_or(0),
            import_at: String::new(),
            tags,
            originals: Vec::new(),
        }
    }
}

impl Indexed {
    pub fn owner(&self) -> &Path {
        if self.folder {
            &self.path
        } else {
            self.path.parent().unwrap_or(&self.path)
        }
    }
}
