use crate::{
    models::{FileItem, Original},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tauri::State;

fn local(m: &fs::Metadata, p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & (0x1000 | 0x40000 | 0x400000 | 0x400) != 0
            || p.to_string_lossy().starts_with(r"\\")
        {
            return false;
        }
    }
    m.is_file()
}
pub(super) fn hash(p: &Path) -> Option<String> {
    let meta = fs::metadata(p).ok()?;
    if !local(&meta, p) {
        return None;
    }
    let mut h = Sha256::new();
    let mut file = fs::File::open(p).ok()?;
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let after = fs::metadata(p).ok()?;
    if after.len() != meta.len() || after.modified().ok() != meta.modified().ok() {
        return None;
    }
    Some(format!("sha256:{:x}", h.finalize()))
}

// Hash outside the library lock. Recheck the file and the current record before saving.
pub(crate) fn fingerprint_dir(store: &Store, dir: &Path) -> Result<()> {
    if !store.settled()?.policy.managed(dir) {
        return Ok(());
    }
    let entries = read_folder(dir)?.files;
    let mut hashes = Vec::new();
    for (name, e) in entries {
        if e.fingerprint.is_some() || !e.meaningful() {
            continue;
        }
        let p = dir.join(&name);
        if fs::metadata(&p).is_ok_and(|m| e.size == Some(m.len() as i64) && e.mtime == modified(&m))
        {
            if let Some(fp) = hash(&p) {
                hashes.push((name, e, fp));
            }
        }
    }
    if hashes.is_empty() {
        return Ok(());
    }
    let mut lib = store.settled()?;
    // The mode can change while the queue hashes a large file.
    if !lib.policy.managed(dir) {
        return Ok(());
    }
    let mut m = lib.read(dir)?;
    let mut changed = false;
    for (name, before, fp) in hashes {
        if let Some(e) = m.files.get_mut(&name) {
            if e == &before
                && fs::metadata(dir.join(&name))
                    .is_ok_and(|m| e.size == Some(m.len() as i64) && e.mtime == modified(&m))
            {
                e.fingerprint = Some(fp);
                changed = true;
            }
        }
    }
    if changed {
        lib.commit(dir, m)?;
        lib.flush()?;
    }
    Ok(())
}
// Copy just same-size candidate records. Checking remote paths and reading large
// files must never hold Store's mutex. The live index is checked again below.
pub(super) struct Candidates(HashMap<u64, Vec<(PathBuf, Option<String>)>>);
pub(super) struct Matches(HashMap<String, Vec<(PathBuf, Option<String>)>>);
pub(super) fn candidates(
    lib: &Library,
    dir: &Path,
    files: &[FileItem],
    m: &Metadata,
) -> Candidates {
    if !lib.policy.writable(dir) {
        return Candidates(HashMap::new());
    }
    let sizes: HashSet<_> = files
        .iter()
        .filter(|f| !f.is_dir && !m.files.contains_key(&f.name))
        .filter_map(|f| f.file_size)
        .collect();
    let mut sources = HashMap::<_, Vec<_>>::new();
    if !sizes.is_empty() {
        let current = key(dir);
        for r in lib.rows.values().filter(|r| !r.folder) {
            if let Some(size) = r.entry.size.map(|v| v as u64) {
                if sizes.contains(&size)
                    && key(r.owner()) != current
                    && lib.policy.writable(r.owner())
                {
                    sources
                        .entry(size)
                        .or_default()
                        .push((r.path.clone(), r.entry.fingerprint.clone()));
                }
            }
        }
        // Include local records not yet ingested into the global index.
        for (name, e) in &m.files {
            if let Some(size) = e.size.map(|v| v as u64) {
                if sizes.contains(&size) {
                    sources
                        .entry(size)
                        .or_default()
                        .push((dir.join(name), e.fingerprint.clone()));
                }
            }
        }
    }
    Candidates(sources)
}

impl Candidates {
    pub(super) fn probe(mut self, files: &[FileItem], m: &Metadata) -> Matches {
        for entries in self.0.values_mut() {
            entries.retain(|(p, _)| {
                matches!(p.try_exists(), Ok(false)) && p.parent().is_some_and(Path::is_dir)
            });
        }
        let mut matched = HashMap::new();
        for f in files {
            if f.is_dir || m.files.contains_key(&f.name) {
                continue;
            }
            let Some(old) = f.file_size.and_then(|size| self.0.get(&size)) else {
                continue;
            };
            let mut actual = None;
            let options: Vec<_> = old
                .iter()
                .filter(|(_, fp)| match fp {
                    Some(expected) => {
                        actual
                            .get_or_insert_with(|| hash(Path::new(&f.path)))
                            .as_ref()
                            == Some(expected)
                    }
                    None => true,
                })
                .cloned()
                .collect();
            if !options.is_empty() {
                matched.insert(f.name.clone(), options);
            }
        }
        Matches(matched)
    }
}

impl Matches {
    pub(super) fn resolve(
        mut self,
        lib: &mut Library,
        files: &[FileItem],
        m: &Metadata,
    ) -> HashMap<String, Vec<Original>> {
        let mut result = HashMap::new();
        for f in files {
            let Some(entries) = self.0.remove(&f.name) else {
                continue;
            };
            if !Path::new(&f.path)
                .parent()
                .is_some_and(|dir| lib.policy.writable(dir))
                || m.files.contains_key(&f.name)
                || lib.dismissed.contains(&key(Path::new(&f.path)))
            {
                continue;
            }
            let mut options = Vec::new();
            for (path, fp) in entries {
                let Some(row) = lib.rows.get(&key(&path)) else {
                    continue;
                };
                if row.folder
                    || !lib.policy.writable(row.owner())
                    || row.entry.size.map(|s| s as u64) != f.file_size
                    || row.entry.fingerprint != fp
                {
                    continue;
                }
                options.push(Original {
                    id: lib.register(&path),
                    path: path.to_string_lossy().into_owned(),
                    verified: fp.is_some(),
                });
            }
            if !options.is_empty() {
                result.insert(f.name.clone(), options);
            }
        }
        result
    }
}
pub(super) fn forget(lib: &mut Library, p: &Path) -> Result<()> {
    ensure!(!p.try_exists()?, "原位置仍存在");
    let dir = p.parent().context("無效路徑")?;
    ensure!(dir.is_dir(), "原目錄離線，請稍後再試");
    let name = file_name(p)?;
    let mut m = lib.read(dir)?;
    // An ordinary untagged file may still be trashed in a browse-only
    // directory. Never remove an existing record or its index association.
    if m.files.contains_key(&name) || m.evaluated.contains(&name) || lib.rows.contains_key(&key(p))
    {
        lib.policy.require_write(dir)?;
    }
    let changed = m.files.remove(&name).is_some() | m.evaluated.remove(&name);
    if changed {
        lib.commit(dir, m)?;
    }
    Ok(())
}
pub(super) fn relocate_history(lib: &mut Library, old: &Path, new: &Path) -> Result<()> {
    let from = key(old);
    let to = key(new);
    if from == to {
        return Ok(());
    }
    let mut history = BTreeMap::new();
    for (k, n) in &lib.history {
        let path = if within(k, &from) {
            format!("{}{}", to, &k[from.len()..])
        } else {
            k.clone()
        };
        *history.entry(path).or_insert(0) += n;
    }
    if history != lib.history {
        atomic_json(&lib.root.join("history.json"), &history)?;
        lib.history = history;
    }
    Ok(())
}
struct CheckedFile {
    meta: fs::Metadata,
    fingerprint: Option<String>,
}
impl CheckedFile {
    fn read(p: &Path) -> Result<Self> {
        let meta = fs::metadata(p)?;
        ensure!(meta.is_file(), "檔案不存在");
        Ok(Self {
            meta,
            fingerprint: hash(p),
        })
    }
    fn verify(self, p: &Path) -> Result<(fs::Metadata, Option<String>)> {
        let now = fs::metadata(p)?;
        ensure!(
            now.is_file()
                && now.len() == self.meta.len()
                && now.modified()? == self.meta.modified()?,
            "檔案已變更，請重新核對"
        );
        Ok((now, self.fingerprint))
    }
}
#[cfg(test)]
pub(super) fn confirm(lib: &mut Library, id: i64, target: &Path) -> Result<()> {
    confirm_checked(lib, id, target, CheckedFile::read(target)?)
}
fn require_relocation(lib: &Library, id: i64, target: &Path) -> Result<PathBuf> {
    let old = lib.path(id)?;
    lib.policy
        .require_write(old.parent().context("原路徑無效")?)?;
    lib.policy
        .require_write(target.parent().context("新路徑無效")?)?;
    Ok(old)
}

fn confirm_checked(lib: &mut Library, id: i64, target: &Path, checked: CheckedFile) -> Result<()> {
    // Validate both sides before writing either side, even if policy changed
    // while the file was being checked outside the store lock.
    let old = require_relocation(lib, id, target)?;
    let dir = old.parent().context("原路徑無效")?;
    let new_dir = target.parent().context("新路徑無效")?;
    ensure!(dir.is_dir() && !old.try_exists()?, "原位置仍存在或目錄離線");
    let mut source = lib.read(dir)?;
    let old_name = file_name(&old)?;
    let name = file_name(target)?;
    let mut e = source.files.remove(&old_name).context("找不到原始紀錄")?;
    let (meta, fp) = checked.verify(target)?;
    ensure!(
        meta.is_file() && e.size == Some(meta.len() as i64),
        "檔案大小已改變"
    );
    ensure!(
        e.fingerprint.is_none() || e.fingerprint == fp,
        "指紋不同，請重新核對"
    );
    e.fingerprint = fp;
    e.stamp(&meta);
    let was_evaluated = source.evaluated.remove(&old_name);
    let evaluate = was_evaluated || super::folder_rule_presets::effective(lib, new_dir)?.is_some();
    let place = |m: &mut Metadata| -> Result<()> {
        ensure!(
            m.files.get(&name).map_or(true, |v| v == &e),
            "目的地已有不同紀錄，請手動核對"
        );
        m.files.insert(name.clone(), e.clone());
        if evaluate {
            m.evaluated.insert(name.clone());
        }
        Ok(())
    };
    if key(dir) == key(new_dir) {
        place(&mut source)?;
        lib.commit(dir, source)?;
    } else {
        let mut dest = lib.read(new_dir)?;
        place(&mut dest)?;
        lib.commit(new_dir, dest)?;
        ensure!(
            lib.read(new_dir)?.files.get(&name) == Some(&e),
            "新位置尚未驗證，原紀錄保留"
        );
        lib.commit(dir, source)
            .context("目的地已儲存，原紀錄未能清理")?;
    }
    relocate_history(lib, &old, target)?;
    Ok(())
}
#[tauri::command]
pub async fn confirm_external_move(
    id: i64,
    path: String,
    store: State<'_, Store>,
) -> Result<(), String> {
    let target = PathBuf::from(path);
    {
        let lib = store.lock().map_err(|e| e.to_string())?;
        require_relocation(&lib, id, &target).map_err(|e| e.to_string())?;
    }
    let (target, file) = check_file(target).await?;
    store.run(|l| confirm_checked(l, id, &target, file))
}
async fn check_file(path: PathBuf) -> Result<(PathBuf, CheckedFile), String> {
    tauri::async_runtime::spawn_blocking(move || {
        CheckedFile::read(&path)
            .map(|f| (path, f))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn accept_external_modification(
    path: String,
    store: State<'_, Store>,
) -> Result<(), String> {
    let path = PathBuf::from(path);
    let parent = path.parent().ok_or("無效路徑")?;
    store
        .lock()
        .map_err(|e| e.to_string())?
        .policy
        .require_write(parent)
        .map_err(|e| e.to_string())?;
    let (p, checked) = check_file(path).await?;
    store.run(|lib| {
        lib.policy.require_write(p.parent().context("無效路徑")?)?;
        let (meta, fp) = checked.verify(&p)?;
        lib.edit(&p, |e| {
            e.stamp(&meta);
            e.fingerprint = fp
        })
    })
}
#[tauri::command]
pub async fn remove_missing(path: String, store: State<'_, Store>) -> Result<(), String> {
    store.run(|lib| {
        let p = Path::new(&path);
        lib.policy.require_write(p.parent().context("無效路徑")?)?;
        forget(lib, p)?;
        lib.history.remove(&key(p));
        lib.save_history()
    })
}
#[tauri::command]
pub async fn dismiss_move(path: String, store: State<'_, Store>) -> Result<(), String> {
    store.run(|lib| {
        lib.dismissed.insert(key(Path::new(&path)));
        Ok(())
    })
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use crate::policy::Mode;

    #[test]
    fn fingerprint_and_confirm_recheck_mode_without_losing_source() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store::open(tmp.path().join("app"))?;
        let old_dir = tmp.path().join("old");
        let new_dir = tmp.path().join("new");
        fs::create_dir(&old_dir)?;
        fs::create_dir(&new_dir)?;
        let old = old_dir.join("First.zip");
        let new = new_dir.join("Second.zip");
        fs::write(&old, b"actual bytes")?;
        let mut m = Metadata::default();
        let e = m.files.entry(file_name(&old)?).or_default();
        e.tags.push("keep".into());
        e.stamp(&fs::metadata(&old)?);
        let doc = ensure_ctp(&old_dir)?.join("metadata.json");
        atomic_json(&doc, &m)?;
        let before = fs::read(&doc)?;
        fingerprint_dir(&store, &old_dir)?;
        assert_eq!(fs::read(&doc)?, before);
        store.lock()?.policy.set(&old_dir, Some(Mode::Tags))?;
        fingerprint_dir(&store, &old_dir)?;
        assert_eq!(fs::read(&doc)?, before);
        let mut lib = store.lock()?;
        lib.ingest(&old_dir, &m)?;
        let id = lib.register(&old);
        fs::rename(&old, &new)?;
        // Destination browse-only: no new file and no source cleanup.
        assert!(confirm(&mut lib, id, &new).is_err());
        assert!(!new_dir.join(".ctp").exists());
        assert_eq!(fs::read(&doc)?, before);
        lib.policy.set(&new_dir, Some(Mode::Full))?;
        let checked = CheckedFile::read(&new)?;
        lib.policy.set(&old_dir, Some(Mode::Browse))?;
        assert!(confirm_checked(&mut lib, id, &new, checked).is_err());
        assert!(forget(&mut lib, &old).is_err());
        assert_eq!(fs::read(&doc)?, before);
        assert!(!new_dir.join(".ctp").exists());
        assert!(lib.rows.contains_key(&key(&old)));
        lib.policy.set(&old_dir, Some(Mode::Tags))?;
        confirm(&mut lib, id, &new)?;
        assert_eq!(lib.read(&new_dir)?.files["Second.zip"].tags, vec!["keep"]);
        assert!(lib.read(&old_dir)?.files.is_empty());
        Ok(())
    }
}
