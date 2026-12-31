use crate::storage::{atomic_json, key, load_json, Store};
use anyhow::{anyhow, ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
};
use tauri::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Browse,
    Tags,
    Full,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Setting {
    path: PathBuf,
    mode: Mode,
}
#[derive(Serialize)]
pub struct Effective {
    mode: Mode,
    source: Option<PathBuf>,
    explicit: bool,
}

type Rules = BTreeMap<String, Setting>;

#[derive(Clone)]
pub struct FolderPolicy {
    file: PathBuf,
    rules: Arc<RwLock<Result<Rules, String>>>,
    default: Mode,
}

fn normalized(dir: &Path) -> Result<PathBuf> {
    ensure!(dir.is_absolute(), "請指定完整資料夾路徑");
    let p: PathBuf = dir.components().collect();
    for part in p.components() {
        ensure!(!matches!(part, Component::ParentDir), "不支援相對路徑");
        if let Component::Normal(name) = part {
            let name = name.to_string_lossy().to_lowercase();
            ensure!(
                name != ".ctp" && !name.starts_with(".ctp-tmp-") && !name.ends_with(['.', ' ']),
                "不支援此資料夾路徑"
            );
        }
    }
    Ok(p)
}
fn id(path: &Path) -> String {
    let k = key(path);
    if let Some(unc) = k.strip_prefix("//?/unc/") {
        return format!("//{unc}");
    }
    k.strip_prefix("//?/").unwrap_or(&k).to_owned()
}
impl FolderPolicy {
    pub fn open(root: &Path) -> Self {
        let file = root.join("folder-modes.json");
        let read = || -> Result<Rules> {
            let mut rules = Rules::new();
            for mut entry in load_json::<Vec<Setting>>(&file)?.unwrap_or_default() {
                entry.path = normalized(&entry.path)?;
                ensure!(
                    rules.insert(id(&entry.path), entry).is_none(),
                    "重複的資料夾設定"
                );
            }
            Ok(rules)
        };
        let rules = read().map_err(|e| {
            format!(
                "資料夾管理設定讀取失敗，暫時採用純瀏覽。請檢查 {}。{e:#}",
                file.display()
            )
        });
        Self {
            file,
            rules: Arc::new(RwLock::new(rules)),
            default: Mode::Browse,
        }
    }
    #[cfg(test)]
    pub fn managed_fixture(root: &Path) -> Self {
        Self {
            default: Mode::Full,
            ..Self::open(root)
        }
    }
    fn effective(&self, rules: &Rules, p: &Path) -> Effective {
        for (i, parent) in p.ancestors().enumerate() {
            if let Some(setting) = rules.get(&id(parent)) {
                return Effective {
                    mode: setting.mode,
                    source: Some(setting.path.clone()),
                    explicit: i == 0,
                };
            }
        }
        Effective {
            mode: self.default,
            source: None,
            explicit: false,
        }
    }
    fn read<T>(&self, f: impl FnOnce(&Rules) -> T) -> Result<T> {
        let guard = self
            .rules
            .read()
            .map_err(|_| anyhow!("無法讀取資料夾管理設定"))?;
        Ok(f(guard.as_ref().map_err(|e| anyhow!("{e}"))?))
    }
    fn mode(&self, dir: &Path) -> Mode {
        normalized(dir)
            .and_then(|p| self.read(|r| self.effective(r, &p).mode))
            .unwrap_or(Mode::Browse)
    }
    pub fn managed(&self, dir: &Path) -> bool {
        self.mode(dir) == Mode::Full
    }
    pub fn writable(&self, dir: &Path) -> bool {
        self.mode(dir) != Mode::Browse
    }
    pub fn require_write(&self, dir: &Path) -> Result<()> {
        ensure!(
            self.writable(dir),
            "「{}」為純瀏覽，請先在「資料夾管理」啟用「僅儲存標籤」或「完整管理」。",
            dir.display()
        );
        Ok(())
    }
    // Hold the shared lock only while committing the thumbnail, never while decoding.
    pub fn write_cache(&self, dir: &Path, write: impl FnOnce() -> Result<()>) -> Result<()> {
        let p = normalized(dir)?;
        self.read(|r| {
            ensure!(
                self.effective(r, &p).mode == Mode::Full,
                "此位置未啟用縮圖快取"
            );
            write()
        })?
    }
    pub fn set(&self, dir: &Path, mode: Option<Mode>) -> Result<()> {
        let path = normalized(dir)?;
        let mut guard = self
            .rules
            .write()
            .map_err(|_| anyhow!("無法變更資料夾管理設定"))?;
        let rules = guard.as_mut().map_err(|e| anyhow!("{e}"))?;
        let mut next = rules.clone();
        if let Some(mode) = mode {
            ensure!(path.is_dir(), "找不到資料夾");
            next.insert(id(&path), Setting { path, mode });
        } else {
            next.remove(&id(&path));
        }
        atomic_json(&self.file, &next.values().cloned().collect::<Vec<_>>())?;
        *rules = next;
        Ok(())
    }
    fn list(&self) -> Result<Vec<Setting>> {
        self.read(|r| r.values().cloned().collect())
    }
}

#[tauri::command]
pub fn folder_mode(store: State<'_, Store>, path: PathBuf) -> Result<Effective, String> {
    let p = normalized(&path).map_err(|e| e.to_string())?;
    let lib = store.lock().map_err(|e| e.to_string())?;
    lib.policy
        .read(|r| lib.policy.effective(r, &p))
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn list_folder_modes(store: State<'_, Store>) -> Result<Vec<Setting>, String> {
    store
        .lock()
        .and_then(|l| l.policy.list())
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn set_folder_mode(
    store: State<'_, Store>,
    path: PathBuf,
    mode: Option<Mode>,
) -> Result<Vec<Setting>, String> {
    let _lock = crate::commands::exclusive_for_policy().map_err(|e| e.to_string())?;
    let entries = store
        .wait_for_writer()
        .and_then(|lib| {
            lib.policy.set(&path, mode)?;
            lib.policy.list()
        })
        .map_err(|e| format!("{e:#}"))?;
    crate::platform::changed();
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inheritance_persistence_and_no_side_effects() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path().join("Books");
        let child = base.join("work");
        let sub = child.join("深層");
        std::fs::create_dir_all(&sub)?;
        let policy = FolderPolicy::open(tmp.path());
        assert!(!policy.writable(&sub));
        policy.set(&base, Some(Mode::Full))?;
        assert!(policy.managed(&sub));
        assert!(!policy.writable(&tmp.path().join("Books2")));
        assert!(!policy.writable(&child.join("../escape")));
        policy.set(&child, Some(Mode::Browse))?;
        assert!(!policy.writable(&sub));
        policy.set(&sub, Some(Mode::Tags))?;
        let reloaded = FolderPolicy::open(tmp.path());
        assert!(reloaded.writable(&sub) && !reloaded.managed(&sub));
        reloaded.set(&sub, None)?;
        assert!(!reloaded.writable(&sub));
        reloaded.set(&child, None)?;
        assert!(reloaded.managed(&sub));
        for p in [base, child, sub] {
            assert!(!p.join(".ctp").exists());
        }
        Ok(())
    }
    #[test]
    fn broken_configuration_is_read_only() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("folder-modes.json");
        std::fs::write(&path, b"broken")?;
        let policy = FolderPolicy::open(tmp.path());
        assert!(!policy.writable(tmp.path()));
        assert!(policy.set(tmp.path(), Some(Mode::Full)).is_err());
        assert_eq!(std::fs::read(path)?, b"broken");
        Ok(())
    }
}
