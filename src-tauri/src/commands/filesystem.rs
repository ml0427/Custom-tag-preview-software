#[tauri::command]
pub async fn open_file(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::{
            core::{HSTRING, PCWSTR},
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        let target = Path::new(&path);
        if !target.is_absolute() || !target.exists() {
            return Err("找不到要開啟的項目".into());
        }
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::null(),
                &HSTRING::from(&path),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(format!(
                "Windows 無法開啟檔案（代碼 {}）",
                result.0 as isize
            ));
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("開啟檔案失敗: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("開啟檔案失敗: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_in_explorer(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // /select, 會打開檔案總管並選中該路徑
        std::process::Command::new("explorer")
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        let parent = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(path.clone());
        std::process::Command::new("xdg-open")
            .arg(&parent)
            .spawn()
            .map_err(|e| format!("開啟檔案總管失敗: {}", e))?;
    }
    Ok(())
}

use crate::{models::FileItem, storage::*};
use anyhow::{ensure, Result};
use std::{fs, path::Path};
use tauri::State;

#[tauri::command]
pub async fn list_drives() -> Vec<String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLogicalDrives() -> u32;
            fn GetDriveTypeW(path: *const u16) -> u32;
        }
        // SAFETY: GetLogicalDrives takes no arguments. The drive strings below are NUL terminated.
        let mask = unsafe { GetLogicalDrives() };
        (0..26)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| format!("{}:\\", (b'A' + i) as char))
            .filter(|d| {
                let w: Vec<_> = d.encode_utf16().chain(Some(0)).collect();
                matches!(unsafe { GetDriveTypeW(w.as_ptr()) }, 2 | 3 | 6)
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}
pub(super) fn list(dir: &Path) -> Result<Vec<FileItem>> {
    ensure!(
        !crate::platform::ignored(dir) && dir.is_dir(),
        "無法讀取目錄 {}",
        dir.display()
    );
    let mut all = Vec::new();
    for f in fs::read_dir(dir)? {
        let f = f?;
        if f.file_name().eq_ignore_ascii_case(".ctp") || !crate::platform::visible(&f.path()) {
            continue;
        }
        let meta = f.metadata()?;
        let p = f.path();
        let is_dir = meta.is_dir();
        let mt = meta.modified().ok().map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        });
        all.push(FileItem {
            settling: !is_dir && crate::platform::settling(&p),
            name: f.file_name().to_string_lossy().into(),
            path: p.to_string_lossy().into(),
            is_dir,
            file_size: (!is_dir).then(|| meta.len()),
            modified_time: mt,
            modified_seconds: modified(&meta),
            extension: if is_dir {
                None
            } else {
                p.extension().map(|s| s.to_string_lossy().into())
            },
        });
    }
    all.sort_by_cached_key(|f| (!f.is_dir, f.name.to_lowercase()));
    Ok(all)
}
#[tauri::command]
pub async fn list_dir_files(path: String) -> Result<Vec<FileItem>, String> {
    tauri::async_runtime::spawn_blocking(move || list(Path::new(&path)).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn list_subdirs(path: String) -> Result<Vec<String>, String> {
    if crate::platform::ignored(Path::new(&path)) {
        return Err("不可瀏覽保留目錄".into());
    }
    let mut dirs: Vec<String> = fs::read_dir(&path)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| {
            let f = entry.ok()?;
            (f.file_type().ok()?.is_dir()
                && !f.file_name().eq_ignore_ascii_case(".ctp")
                && crate::platform::visible(&f.path()))
            .then(|| f.path().to_string_lossy().into())
        })
        .collect();
    dirs.sort();
    Ok(dirs)
}
#[tauri::command]
pub async fn record_item_open(path: String, store: State<'_, Store>) -> Result<(), String> {
    store.run(|lib| {
        let p = Path::new(&path);
        ensure!(p.exists(), "找不到項目");
        lib.sync.check_path(p)?;
        let mut history = lib.history.clone();
        *history.entry(key(p)).or_default() += 1;
        atomic_json(&lib.root.join("history.json"), &history)?;
        lib.history = history;
        Ok(())
    })
}
#[tauri::command]
pub async fn set_item_category(
    id: i64,
    category: String,
    store: State<'_, Store>,
) -> Result<(), String> {
    store.run(|lib| lib.edit(&lib.path(id)?, |e| e.category = Some(category)))
}

#[tauri::command]
pub async fn trash_item(
    path: String,
    allow_missing: Option<bool>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    if allow_missing.unwrap_or(false) && matches!(Path::new(&path).try_exists(), Ok(false)) {
        use tauri::Manager;
        return app.state::<Store>().run(|lib| {
            super::transfer::validate_path(Path::new(&path))?;
            super::external::forget(lib, Path::new(&path))
        });
    }
    let report = super::transfer::trash_items(vec![path], app).await?;
    if let Some(error) = report.failed.into_iter().next() {
        return Err(error.error);
    }
    Ok(())
}
