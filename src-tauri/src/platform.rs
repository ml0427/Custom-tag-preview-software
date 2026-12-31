//! The app owns one library and a set of independent explorer windows.
use crate::{
    models::Item,
    storage::{key, read_metadata, Entry, Store},
};
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WebviewWindowBuilder};

const SETTINGS: &str = "settings";
static NEXT: AtomicU64 = AtomicU64::new(1);
static FLAGS: AtomicU8 = AtomicU8::new(4);
static CHANGES: OnceLock<mpsc::Sender<Message>> = OnceLock::new();
enum Message {
    Subscribe(String, Vec<String>),
    Release(String),
    File(notify::Result<notify::Event>),
    Library,
}
type Token = Arc<AtomicBool>;
#[derive(Default)]
pub struct Session {
    payloads: Mutex<HashMap<String, Value>>,
    searches: Mutex<HashMap<(String, String), Token>>,
    settings_open: Mutex<()>,
}

fn send(msg: Message) {
    if let Some(tx) = CHANGES.get() {
        let _ = tx.send(msg);
    }
}
pub fn changed() {
    send(Message::Library)
}
pub fn install(app: &AppHandle) {
    app.manage(Session::default());
    let (tx, rx) = mpsc::channel();
    let _ = CHANGES.set(tx);
    let app = app.clone();
    std::thread::spawn(move || monitor(app, rx));
}
pub fn release(app: &AppHandle, label: &str) {
    if let Some(state) = app.try_state::<Session>() {
        if let Ok(mut payloads) = state.payloads.lock() {
            payloads.remove(label);
        }
        if let Ok(mut running) = state.searches.lock() {
            running.retain(|(name, _), v| {
                if name == label {
                    v.store(true, Ordering::Release);
                    false
                } else {
                    true
                }
            });
        }
    }
    send(Message::Release(label.to_owned()))
}
pub fn spawn_window(app: &AppHandle, payload: Value) -> Result<(), String> {
    let label = format!("explorer-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mut cfg = app.config().app.windows[0].clone();
    cfg.label = label.clone();
    cfg.create = true;
    app.state::<Session>()
        .payloads
        .lock()
        .map_err(|_| "視窗資料無法使用")?
        .insert(label.clone(), payload);
    let result = WebviewWindowBuilder::from_config(app, &cfg).and_then(|builder| builder.build());
    if let Err(e) = result {
        release(app, &label);
        return Err(e.to_string());
    }
    Ok(())
}
#[tauri::command]
pub async fn new_window(app: AppHandle, payload: Value) -> Result<(), String> {
    spawn_window(&app, payload)
}

fn explorer(label: &str) -> bool {
    label == "main" || label.starts_with("explorer-")
}

fn settings_config(base: &WindowConfig) -> WindowConfig {
    // Keep the explorer's URL and visibility, including hidden test runs.
    let mut cfg = base.clone();
    cfg.label = SETTINGS.into();
    cfg.create = true;
    cfg.title = "設定 · 檔案支配者".into();
    cfg.width = 1040.;
    cfg.height = 740.;
    cfg.min_width = Some(740.);
    cfg.min_height = Some(500.);
    cfg.x = None;
    cfg.y = None;
    cfg.center = true;
    cfg.resizable = true;
    cfg.maximized = false;
    cfg.fullscreen = false;
    cfg.focus = cfg.visible;
    cfg
}

// Called after Tauri removes the destroyed window from its manager. Never
// wait on settings_open here: WebView2 creation itself needs the event loop.
pub fn explorer_closed(app: &AppHandle, label: &str) {
    if !explorer(label) {
        return;
    }
    let windows = app.webview_windows();
    if !windows.keys().any(|id| explorer(id)) {
        if let Some(settings) = windows.get(SETTINGS) {
            if let Err(error) = settings.destroy() {
                log::warn!("無法關閉設定視窗：{error}");
            }
        }
    }
}

fn show_settings(app: &AppHandle) -> Result<(), String> {
    let session = app.state::<Session>();
    // Serialize lookup and creation across all explorer windows.
    let _opening = session
        .settings_open
        .lock()
        .map_err(|_| "設定視窗無法使用")?;
    let windows = app.webview_windows();
    if !windows.keys().any(|id| explorer(id)) {
        return Err("檔案總管已關閉".into());
    }
    let cfg = settings_config(&app.config().app.windows[0]);
    if let Some(window) = windows.get(SETTINGS) {
        if cfg.visible {
            window.unminimize().map_err(|e| e.to_string())?;
            window.show().map_err(|e| e.to_string())?;
            window.set_focus().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    let result = WebviewWindowBuilder::from_config(app, &cfg).and_then(|builder| builder.build());
    let window = result.map_err(|e| {
        release(app, SETTINGS);
        e.to_string()
    })?;
    // The last explorer can close between lookup and build.
    if !app.webview_windows().keys().any(|id| explorer(id)) {
        window.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || show_settings(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn startup(window: WebviewWindow, state: State<Session>) -> Value {
    let label = window.label();
    let payload = state.payloads.lock().ok().and_then(|mut m| m.remove(label));
    json!({"label":label,"main":label=="main","payload":payload})
}
#[tauri::command]
pub fn watch_folders(window: WebviewWindow, paths: Vec<String>) {
    send(Message::Subscribe(window.label().to_string(), paths))
}
pub(crate) fn ignored(p: &Path) -> bool {
    p.components().any(|c| {
        c.as_os_str().eq_ignore_ascii_case(".ctp")
            || c.as_os_str().to_string_lossy().starts_with(".ctp-tmp-")
    })
}
fn parent_of_event(p: &Path) -> Option<PathBuf> {
    let dir = p.parent()?;
    if dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(".ctp"))
    {
        return p
            .file_name()?
            .eq_ignore_ascii_case("metadata.json")
            .then(|| dir.parent().map(Path::to_path_buf))
            .flatten();
    }
    if p.file_name()?.eq_ignore_ascii_case(".ctp") {
        return Some(dir.into());
    }
    (!ignored(p)).then(|| dir.into())
}
// A watcher is shared across tabs and windows. Only the parent and the actual
// .ctp directory are subscribed, never the thumbnails or an entire volume tree.
// Publish names immediately but defer rules, hashing and thumbnail reads until
// writes settle. Windows also lets us detect a writer even while it is idle.
static PENDING: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();
fn pending() -> &'static Mutex<HashMap<PathBuf, Instant>> {
    PENDING.get_or_init(Mutex::default)
}
pub(crate) fn settling(path: &Path) -> bool {
    if path.extension().is_some_and(|ext| {
        ["crdownload", "partial", "part", "download"]
            .iter()
            .any(|x| ext.eq_ignore_ascii_case(x))
    }) {
        return true;
    }
    pending().lock().is_ok_and(|map| map.contains_key(path))
}
fn open_writer(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_DELETE. Sharing violation means an open writer.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(5)
            .open(path)
            .is_err_and(|e| e.raw_os_error() == Some(32))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}
fn settle(changed: &mut BTreeSet<PathBuf>) {
    let ready = if let Ok(map) = pending().lock() {
        map.iter()
            .filter(|(_, t)| t.elapsed() >= Duration::from_millis(1200))
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>()
    } else {
        return;
    };
    for path in ready {
        let busy = open_writer(&path);
        if let Ok(mut map) = pending().lock() {
            if busy {
                map.insert(path, Instant::now());
            } else {
                map.remove(&path);
                if let Some(dir) = path.parent() {
                    changed.insert(dir.to_path_buf());
                }
            }
        }
    }
}

fn monitor(app: AppHandle, rx: mpsc::Receiver<Message>) {
    let mut watcher = notify::recommended_watcher(|event| send(Message::File(event))).ok();
    let mut tabs: HashMap<String, Vec<String>> = HashMap::new();
    let mut active = BTreeMap::<String, PathBuf>::new();
    let mut changed_dirs = BTreeSet::<PathBuf>::new();
    let mut all = false;
    let mut update = true;
    let mut last = Instant::now();
    let mut last_refresh = last;
    let mut last_watch = last;
    let mut check = Instant::now();
    loop {
        let msg = rx.recv_timeout(Duration::from_millis(120));
        match msg {
            Ok(Message::Subscribe(label, paths)) => {
                tabs.insert(label, paths);
                update = true;
            }
            Ok(Message::Release(label)) => {
                tabs.remove(&label);
                update = true;
            }
            Ok(Message::Library) => {
                all = true;
                last = Instant::now();
            }
            Ok(Message::File(Ok(e))) => {
                if e.need_rescan() {
                    all = true;
                    update = true;
                }
                if !matches!(e.kind, notify::EventKind::Access(_)) {
                    for path in e.paths {
                        if let Some(dir) = parent_of_event(&path) {
                            if path
                                .file_name()
                                .is_some_and(|n| n.eq_ignore_ascii_case(".ctp"))
                            {
                                update = true
                            }
                            if !ignored(&path) && !matches!(e.kind, notify::EventKind::Remove(_)) {
                                if let Ok(mut map) = pending().lock() {
                                    map.insert(path, Instant::now());
                                }
                            }
                            changed_dirs.insert(dir);
                            last = Instant::now();
                        }
                    }
                }
            }
            Ok(Message::File(Err(_))) => {
                all = true;
                update = true;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if check.elapsed() > Duration::from_millis(200) {
            settle(&mut changed_dirs);
            check = Instant::now();
        }
        if update || last_watch.elapsed() > Duration::from_secs(8) {
            let mut desired = BTreeMap::new();
            for p in tabs
                .values()
                .flatten()
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && !ignored(p))
            {
                let c = p.join(".ctp");
                desired.insert(key(&p), p);
                if c.is_dir() && !linked(&c) {
                    desired.insert(key(&c), c);
                }
            }
            if let Some(w) = watcher.as_mut() {
                active.retain(|k, p| {
                    if !desired.contains_key(k) || !p.is_dir() {
                        let _ = w.unwatch(p);
                        false
                    } else {
                        true
                    }
                });
                for (k, p) in desired {
                    if let std::collections::btree_map::Entry::Vacant(slot) = active.entry(k) {
                        if w.watch(&p, RecursiveMode::NonRecursive).is_ok() {
                            if !update {
                                changed_dirs.insert(p.clone());
                            }
                            slot.insert(p);
                        }
                    }
                }
            }
            last_watch = Instant::now();
            update = false;
        }
        if (all || !changed_dirs.is_empty())
            && (last.elapsed() > Duration::from_millis(330)
                || last_refresh.elapsed() > Duration::from_secs(2))
        {
            if all {
                changed_dirs.clear();
            }
            let _ = app.emit("library-changed", std::mem::take(&mut changed_dirs));
            last_refresh = Instant::now();
            all = false;
        }
    }
}
fn linked(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        fs::symlink_metadata(p)
            .map(|m| m.file_attributes() & 0x400 != 0)
            .unwrap_or(true)
    }
    #[cfg(not(windows))]
    {
        p.is_symlink()
    }
}
pub fn visible(p: &Path) -> bool {
    if ignored(p) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let flags = FLAGS.load(Ordering::Relaxed);
        if flags & 3 != 3 {
            if let Ok(m) = fs::symlink_metadata(p) {
                let attr = m.file_attributes();
                if (attr & 2 != 0 && flags & 1 == 0) || (attr & 4 != 0 && flags & 2 == 0) {
                    return false;
                }
            }
        }
    }
    true
}
#[tauri::command]
pub fn set_visibility(
    hidden: Option<bool>,
    system: Option<bool>,
    extensions: Option<bool>,
) -> Value {
    #[cfg(windows)]
    let (h, s, e) = crate::shell::explorer_options();
    #[cfg(not(windows))]
    let (h, s, e) = (false, false, true);
    let (h, s, e) = (
        hidden.unwrap_or(h),
        system.unwrap_or(s),
        extensions.unwrap_or(e),
    );
    let bits = (h as u8) | ((s as u8) << 1) | ((e as u8) << 2);
    if FLAGS.swap(bits, Ordering::Relaxed) != bits {
        changed()
    }
    json!({"hidden":h,"system":s,"extensions":e})
}

#[derive(Clone, Serialize)]
struct Found {
    path: PathBuf,
    folder: bool,
    entry: Entry,
}
fn scan(
    store: Option<&Store>,
    path: PathBuf,
    query: &str,
    recursive: bool,
    cancel: &AtomicBool,
    mut publish: impl FnMut(Vec<Found>) -> Result<(), String>,
) -> Result<usize, String> {
    if !path.is_absolute() || ignored(&path) || !path.is_dir() {
        return Err("搜尋位置無法使用".into());
    }
    let mut pending = vec![path];
    let term = query.trim().to_lowercase();
    let mut batch = Vec::new();
    let mut skipped = 0;
    let mut last = Instant::now();
    while let Some(dir) = pending.pop() {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            skipped += 1;
            continue;
        };
        let overlay = store.and_then(|s| s.lock().ok()?.sync.view(&dir).cloned());
        let mut meta = overlay
            .map(Ok)
            .unwrap_or_else(|| read_metadata(&dir))
            .unwrap_or_else(|_| {
                skipped += 1;
                Default::default()
            });
        for file in entries {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            let Ok(file) = file else {
                skipped += 1;
                continue;
            };
            let path = file.path();
            if !visible(&path) {
                continue;
            }
            let Ok(attr) = file.metadata() else {
                skipped += 1;
                continue;
            };
            let folder = attr.is_dir();
            let name = file.file_name().to_string_lossy().to_string();
            let entry = if folder {
                if linked(&path) {
                    continue;
                }
                if recursive {
                    pending.push(path.clone());
                }
                read_metadata(&path).map(|m| m.folder).unwrap_or_else(|_| {
                    skipped += 1;
                    Entry::default()
                })
            } else {
                let mut item = meta.files.remove(&name).unwrap_or_default();
                item.stamp(&attr);
                item
            };
            if name.to_lowercase().contains(&term) || entry.note.to_lowercase().contains(&term) {
                batch.push(Found {
                    path,
                    folder,
                    entry,
                });
            }
            if !batch.is_empty()
                && (batch.len() >= 128 || last.elapsed() > Duration::from_millis(100))
            {
                publish(std::mem::take(&mut batch))?;
                last = Instant::now();
            }
        }
    }
    if !batch.is_empty() && !cancel.load(Ordering::Acquire) {
        publish(batch)?
    }
    Ok(skipped)
}
#[tauri::command]
pub fn cancel_search(window: WebviewWindow, state: State<Session>, id: String) {
    if let Ok(searches) = state.searches.lock() {
        if let Some(t) = searches.get(&(window.label().into(), id)) {
            t.store(true, Ordering::Release)
        }
    }
}
#[tauri::command]
pub async fn search_directory(
    window: WebviewWindow,
    id: String,
    path: String,
    query: String,
    recursive: bool,
    results: tauri::ipc::Channel<Vec<Item>>,
) -> Result<usize, String> {
    let k = (window.label().to_string(), id);
    let flag = Arc::new(AtomicBool::new(false));
    let session = window.state::<Session>();
    session
        .searches
        .lock()
        .map_err(|_| "搜尋無法啟動")?
        .insert(k.clone(), flag.clone());
    let app = window.app_handle().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<Store>();
        scan(
            Some(&store),
            path.into(),
            &query,
            recursive,
            &flag,
            |batch| {
                let items = {
                    let mut lib = store.lock().map_err(|e| e.to_string())?;
                    batch
                        .into_iter()
                        .map(|r| lib.render(&r.path, r.folder, &r.entry, true))
                        .collect()
                };
                results.send(items).map_err(|e| e.to_string())
            },
        )
    })
    .await;
    if let Ok(mut s) = session.searches.lock() {
        s.remove(&k);
    }
    result.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_is_independent_and_inherits_hidden_mode() {
        let mut base = WindowConfig::default();
        base.visible = false;
        base.maximized = true;
        let cfg = settings_config(&base);
        assert_eq!(cfg.label, SETTINGS);
        assert!(!cfg.visible && !cfg.focus && !cfg.maximized);
        assert!(cfg.center && cfg.resizable);
        assert_eq!((cfg.min_width, cfg.min_height), (Some(740.), Some(500.)));
        assert!(base.maximized);
        assert!(explorer("main") && explorer("explorer-17"));
        assert!(!explorer(SETTINGS));
        base.visible = true;
        assert!(settings_config(&base).focus);
    }
    #[test]
    fn defer_partial_downloads_without_hiding_them() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("下載.zip");
        std::fs::write(&file, b"partial").unwrap();
        assert!(settling(&d.path().join("a.CrDownload")));
        assert!(visible(&file));
        pending()
            .lock()
            .unwrap()
            .insert(file.clone(), Instant::now());
        assert!(settling(&file));
        let mut changed = BTreeSet::new();
        settle(&mut changed);
        assert!(changed.is_empty());
        pending()
            .lock()
            .unwrap()
            .insert(file.clone(), Instant::now() - Duration::from_secs(2));
        settle(&mut changed);
        assert!(!settling(&file));
        assert!(changed.contains(d.path()));
    }
    #[test]
    fn search_reads_names_notes_not_tags_and_never_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let d = root.join("作品");
        fs::create_dir(&d).unwrap();
        fs::write(d.join("other.zip"), b"file").unwrap();
        fs::write(root.join("needle.jpg"), b"file").unwrap();
        let mut m = crate::storage::Metadata::default();
        m.files.insert(
            "other.zip".into(),
            Entry {
                note: "needle".into(),
                tags: vec!["tagonly".into()],
                ..Default::default()
            },
        );
        let path = crate::storage::ensure_ctp(&d)
            .unwrap()
            .join("metadata.json");
        crate::storage::atomic_json(&path, &m).unwrap();
        let data = fs::read(&path).unwrap();
        let count = |term: &str, recursive| {
            let mut n = 0;
            scan(
                None,
                root.into(),
                term,
                recursive,
                &AtomicBool::new(false),
                |rows| {
                    n += rows.len();
                    Ok(())
                },
            )
            .unwrap();
            n
        };
        assert_eq!(count("needle", true), 2);
        assert_eq!(count("needle", false), 1);
        assert_eq!(count("tagonly", true), 0);
        assert_eq!(count("metadata", true), 0);
        assert!(!root.join(".ctp").exists());
        assert_eq!(data, fs::read(&path).unwrap());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
    #[test]
    fn cancel_at_first_batch() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..180 {
            fs::write(tmp.path().join(i.to_string()), []).unwrap();
        }
        let flag = AtomicBool::new(false);
        let mut n = 0;
        scan(None, tmp.path().into(), "", true, &flag, |rows| {
            n += rows.len();
            flag.store(true, Ordering::Release);
            Ok(())
        })
        .unwrap();
        assert!((1..=128).contains(&n));
    }
    #[test]
    fn only_metadata_events_refresh_owner() {
        let dir = Path::new("book");
        assert_eq!(
            parent_of_event(&dir.join(".ctp/metadata.json")),
            Some(dir.into())
        );
        assert_eq!(parent_of_event(&dir.join(".ctp/thumbnails/id.jpg")), None);
        assert_eq!(parent_of_event(&dir.join(".ctp/.ctp-tmp-a")), None);
    }
}
