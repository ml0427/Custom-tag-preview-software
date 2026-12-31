//! Windows shell integration. No installation of shell extensions.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{io::Cursor, mem::size_of, os::windows::process::CommandExt, path::Path};
use tauri::WebviewWindow;
use windows::{
    core::{w, Interface, HSTRING, PCSTR, PCWSTR, PSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::*, DataExchange::*, Memory::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

type Response<T> = Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
struct Apartment;
impl Apartment {
    fn enter() -> Response<Self> {
        // Each worker balances its own apartment, including S_FALSE.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(error)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn allowed(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        && !path.contains('\0')
        && !p.components().any(|c| {
            c.as_os_str().eq_ignore_ascii_case(".ctp") || c == std::path::Component::ParentDir
        })
}
pub fn explorer_options() -> (bool, bool, bool) {
    let read = |name: PCWSTR, default: u32| {
        let mut v = 0u32;
        let mut size = 4;
        // Read only the Explorer display options for the current Windows user.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
                name,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut v as *mut u32).cast()),
                Some(&mut size),
            )
        };
        if result.is_ok() {
            v
        } else {
            default
        }
    };
    (
        read(w!("Hidden"), 2) == 1,
        read(w!("ShowSuperHidden"), 0) == 1,
        read(w!("HideFileExt"), 1) == 0,
    )
}
#[tauri::command]
pub async fn disk_space(path: String) -> Response<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mut free, mut total) = (0u64, 0u64);
        if !allowed(&path) {
            return Err("無效位置".into());
        }
        unsafe {
            GetDiskFreeSpaceExW(
                &HSTRING::from(&path),
                Some(&mut free),
                Some(&mut total),
                None,
            )
            .map_err(error)?;
        }
        Ok(json!({"free":free,"total":total}))
    })
    .await
    .map_err(error)?
}
#[tauri::command]
pub async fn quick_folders() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(||{
        // Ask the user's Shell for pinned folders. A fixed script avoids passing
        // file names through an interpreter. Never enumerate recent documents.
        let mut pins=Vec::new();
        if let Some(os)=std::env::var_os("SystemRoot"){
            let ps=Path::new(&os).join("System32/WindowsPowerShell/v1.0/powershell.exe");
            let command=r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);$s=New-Object -ComObject Shell.Application;$q=$s.Namespace('shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}');foreach($f in $q.Items()){if($f.IsFolder -and $f.IsFileSystem -and $f.ExtendedProperty('System.Home.IsPinned') -eq $true){$f.Path}}"#;
            if let Ok(out)=std::process::Command::new(ps).creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-STA","-Command",command]).output(){
                for s in String::from_utf8_lossy(&out.stdout).lines(){
                    if allowed(s)&&!pins.iter().any(|p:&String|p.eq_ignore_ascii_case(s)){pins.push(s.into())}
                }
            }
        }
        if pins.is_empty(){
            pins=[dirs::desktop_dir(),dirs::download_dir(),dirs::document_dir(),dirs::picture_dir(),dirs::audio_dir(),dirs::video_dir()].into_iter().flatten().filter(|p|p.is_dir()).map(|p|p.to_string_lossy().into_owned()).collect();
        }
        pins
    }).await.unwrap_or_default()
}
struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
// A few Shell folder thumbnail providers flatten transparent padding to
// opaque black. Only retry folders, never modify the RGB values of a photo.
fn black_padding(data: &[u8], width: usize) -> bool {
    let stride = width * 4;
    if stride < 4
        || data.len() < stride
        || !data.chunks_exact(4).all(|p| p[3] == data[3])
        || !matches!(data[3], 0 | 255)
    {
        return false;
    }
    [0, stride - 4, data.len() - stride, data.len() - 4]
        .iter()
        .all(|&i| data[i..i + 3] == [0, 0, 0])
}
fn image_for(path: &str, size: i32, icon_only: bool) -> Response<String> {
    let _sta = Apartment::enter()?;
    if !allowed(path) {
        return Err("無效位置".into());
    }
    // Shell owns the extractor. The returned HBITMAP belongs to this call.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(error)?;
        let dim = SIZE { cx: size, cy: size };
        let icon_only = icon_only
            || std::fs::symlink_metadata(path).is_ok_and(|m| {
                use std::os::windows::fs::MetadataExt;
                m.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0
            });
        let flags = if icon_only {
            SIIGBF_ICONONLY
        } else {
            SIIGBF_RESIZETOFIT
        };
        let bitmap = Bitmap(
            factory
                .GetImage(dim, flags)
                .or_else(|_| factory.GetImage(dim, SIIGBF_ICONONLY))
                .map_err(error)?,
        );
        let mut bm = BITMAP::default();
        if GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as _,
            Some((&mut bm as *mut BITMAP).cast()),
        ) == 0
            || !(1..=4096).contains(&bm.bmWidth)
            || !(1..=4096).contains(&bm.bmHeight)
        {
            return Err("原生圖示尺寸無效".into());
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bm.bmWidth,
            biHeight: -bm.bmHeight,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bytes = vec![0u8; (bm.bmWidth * bm.bmHeight * 4) as usize];
        let dc = GetDC(None);
        let rows = GetDIBits(
            dc,
            bitmap.0,
            0,
            bm.bmHeight as u32,
            Some(bytes.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        if rows != bm.bmHeight {
            return Err("無法讀取原生圖示".into());
        }
        if !icon_only && black_padding(&bytes, bm.bmWidth as usize) && Path::new(path).is_dir() {
            if let Ok(icon) = image_for(path, size, true) {
                return Ok(icon);
            }
        }
        let opaque = bytes.chunks_exact(4).all(|v| v[3] == 0);
        for px in bytes.chunks_exact_mut(4) {
            px.swap(0, 2);
            if opaque {
                px[3] = 255
            }
        }
        let img = image::RgbaImage::from_raw(bm.bmWidth as u32, bm.bmHeight as u32, bytes)
            .ok_or("圖示格式無效")?;
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png)
            .map_err(error)?;
        Ok(format!(
            "data:image/png;base64,{}",
            STANDARD.encode(png.into_inner())
        ))
    }
}
#[tauri::command]
pub async fn native_image(path: String, size: i32, icon_only: bool) -> Response<String> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _permit = LIMIT.acquire().await.map_err(error)?;
    tauri::async_runtime::spawn_blocking(move || image_for(&path, size.clamp(16, 512), icon_only))
        .await
        .map_err(error)?
}
#[tauri::command]
pub async fn properties(window: WebviewWindow, path: String) -> Response<()> {
    if !allowed(&path) {
        return Err("無效位置".into());
    }
    let hwnd = window.hwnd().map_err(error)?.0 as usize;
    tauri::async_runtime::spawn_blocking(move || {
        let _sta = Apartment::enter()?;
        unsafe {
            SHObjectProperties(
                Some(HWND(hwnd as _)),
                SHOP_FILEPATH,
                &HSTRING::from(path),
                None,
            )
            .ok()
            .map_err(error)
        }
    })
    .await
    .map_err(error)?
}

// File clipboard uses CF_HDROP and the Shell's Preferred DropEffect. The OS
// takes ownership of moveable memory only after SetClipboardData succeeds.
struct Clipboard;
impl Clipboard {
    fn open(window: &WebviewWindow) -> Response<Self> {
        unsafe {
            OpenClipboard(Some(window.hwnd().map_err(error)?)).map_err(error)?;
        }
        Ok(Self)
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
fn put_clip(format: u32, bytes: &[u8]) -> Response<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(error)?;
        let data = GlobalLock(h);
        if data.is_null() {
            let _ = GlobalFree(Some(h));
            return Err("剪貼簿記憶體不足".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
        let _ = GlobalUnlock(h);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(error(e));
        }
    }
    Ok(())
}
const FILE_DROP: u32 = 15;
#[tauri::command]
pub fn write_clipboard(window: WebviewWindow, paths: Vec<String>, action: String) -> Response<()> {
    if paths.is_empty() || paths.iter().any(|s| !allowed(s)) {
        return Err("無效的檔案選取".into());
    }
    let _guard = Clipboard::open(&window)?;
    unsafe {
        EmptyClipboard().map_err(error)?;
    }
    if action == "copyPath" {
        let text: Vec<u8> = paths
            .join("\r\n")
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        return put_clip(13, &text);
    }
    // DROPFILES header: 20 byte offset, POINT, fNC=false, fWide=true.
    let mut data = vec![0u8; 20];
    data[0] = 20;
    data[16] = 1;
    data.extend(
        paths
            .join("\0")
            .encode_utf16()
            .chain([0, 0])
            .flat_map(u16::to_le_bytes),
    );
    put_clip(FILE_DROP, &data)?;
    let format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    put_clip(
        format,
        &(if action == "cut" { 2u32 } else { 1u32 }).to_le_bytes(),
    )
}
#[tauri::command]
pub fn read_clipboard(window: WebviewWindow) -> Response<Value> {
    let _guard = Clipboard::open(&window)?;
    let mut paths = Vec::new();
    let mut cut = false;
    unsafe {
        let h = GetClipboardData(FILE_DROP).map_err(|_| "剪貼簿中沒有檔案")?;
        let drop = HDROP(h.0);
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let len = DragQueryFileW(drop, i, None);
            if len == 0 || len > 32768 {
                return Err("無效的檔案路徑".into());
            }
            let mut s = vec![0u16; len as usize + 1];
            if DragQueryFileW(drop, i, Some(&mut s)) != len {
                return Err("讀取檔案剪貼簿失敗".into());
            }
            let path = String::from_utf16(&s[..len as usize]).map_err(error)?;
            if !allowed(&path) {
                return Err("不可操作保留路徑".into());
            }
            paths.push(path);
        }
        if let Ok(h) = GetClipboardData(RegisterClipboardFormatW(w!("Preferred DropEffect"))) {
            let mem = HGLOBAL(h.0);
            if GlobalSize(mem) >= 4 {
                let ptr = GlobalLock(mem);
                if !ptr.is_null() {
                    cut = ptr.cast::<u32>().read_unaligned() == 2;
                    let _ = GlobalUnlock(mem);
                }
            }
        }
    }
    Ok(json!({"paths":paths,"cut":cut}))
}

#[derive(Debug, Deserialize)]
pub struct MenuItem {
    label: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    children: Vec<MenuItem>,
}
struct OwnedMenu(HMENU);
impl Drop for OwnedMenu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
struct Pidl(*mut Common::ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}
struct MenuHook(Option<IContextMenu2>, Option<IContextMenu3>);
// SAFETY: Only installed on the owning UI thread for the duration of the
// synchronous modal TrackPopupMenuEx call. Keep COM objects alive until removal.
unsafe extern "system" fn menu_message(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    if matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) {
        let handler = &*(data as *const MenuHook);
        if let Some(menu) = &handler.1 {
            let mut out = LRESULT(0);
            if menu.HandleMenuMsg2(msg, wp, lp, Some(&mut out)).is_ok() {
                return out;
            }
        } else if let Some(menu) = &handler.0 {
            if msg != WM_MENUCHAR && menu.HandleMenuMsg(msg, wp, lp).is_ok() {
                return LRESULT(0);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
unsafe fn context(hwnd: HWND, paths: &[String], dir: Option<&str>) -> Response<IContextMenu> {
    if paths.is_empty() {
        let folder: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(dir.ok_or("未選取資料夾")?), None)
                .map_err(error)?;
        let folder: IShellFolder = folder.BindToHandler(None, &BHID_SFObject).map_err(error)?;
        return folder.CreateViewObject(hwnd).map_err(error);
    }
    let mut ids = Vec::new();
    for path in paths {
        let mut ptr = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path), None, &mut ptr, 0, None).map_err(error)?;
        ids.push(Pidl(ptr));
    }
    if paths
        .iter()
        .all(|s| Path::new(s).parent() == Path::new(&paths[0]).parent())
    {
        let mut children = Vec::new();
        let mut parent = None;
        for id in &ids {
            let mut child = std::ptr::null_mut();
            let folder: IShellFolder = SHBindToParent(id.0, Some(&mut child)).map_err(error)?;
            children.push(child as *const _);
            parent = Some(folder);
        }
        if let Some(p) = parent {
            if let Ok(menu) = p.GetUIObjectOf::<IContextMenu>(hwnd, &children, None) {
                return Ok(menu);
            }
        }
    }
    // A selection in tag search may have no filesystem parent in common.
    // Absolute PIDLs are relative to the Windows Shell desktop.
    let desktop = SHGetDesktopFolder().map_err(error)?;
    let mut absolute: Vec<_> = ids.iter().map(|i| i.0).collect();
    let mut args = DEFCONTEXTMENU {
        hwnd,
        psf: std::mem::ManuallyDrop::new(Some(desktop)),
        cidl: absolute.len() as u32,
        apidl: absolute.as_mut_ptr(),
        ..Default::default()
    };
    let result = SHCreateDefaultContextMenu(&args);
    std::mem::ManuallyDrop::drop(&mut args.psf);
    result.map_err(error)
}
const FIRST_APP: usize = 0x6000;
unsafe fn append_items(
    parent: HMENU,
    items: &[MenuItem],
    commands: &mut Vec<String>,
) -> Response<()> {
    for item in items {
        let label = HSTRING::from(item.label.replace('&', "&&"));
        if item.label.is_empty() {
            AppendMenuW(parent, MF_SEPARATOR, 0, None).map_err(error)?;
        } else if !item.children.is_empty() {
            let sub = OwnedMenu(CreatePopupMenu().map_err(error)?);
            append_items(sub.0, &item.children, commands)?;
            AppendMenuW(parent, MF_POPUP, sub.0 .0 as usize, &label).map_err(error)?;
            std::mem::forget(sub); // now owned by the parent menu
        } else {
            if commands.len() >= 0x9ffe {
                return Err("選單項目過多，請從側欄搜尋".into());
            }
            let flags = if item.action.is_empty() {
                MF_GRAYED
            } else {
                MF_STRING
            };
            AppendMenuW(parent, flags, FIRST_APP + commands.len(), &label).map_err(error)?;
            commands.push(item.action.clone());
        }
    }
    Ok(())
}

fn route(verb: &str) -> Option<&'static str> {
    Some(match verb.to_ascii_lowercase().as_str() {
        "copy" => "copy",
        "cut" => "cut",
        "paste" => "paste",
        "pastelink" => "pasteLink",
        "delete" => "trash",
        "rename" => "rename",
        "copyaspath" => "copyPath",
        "open" | "explore" => "open",
        "opennewwindow" => "openWindow",
        "opennewtab" => "openTab",
        "newfolder" => "newFolder",
        "undo" => "undo",
        "redo" => "redo",
        "link" => "shortcut",
        _ => return None,
    })
}
unsafe fn verb_for(shell: &IContextMenu, offset: u32) -> String {
    let mut name = [0u16; 256];
    if shell
        .GetCommandString(
            offset as usize,
            GCS_VERBW,
            None,
            PSTR(name.as_mut_ptr().cast()),
            255,
        )
        .is_ok()
        && name[0] != 0
    {
        return String::from_utf16_lossy(&name[..name.iter().position(|v| *v == 0).unwrap_or(255)]);
    }
    let mut s = [0u8; 256];
    if shell
        .GetCommandString(offset as usize, GCS_VERBA, None, PSTR(s.as_mut_ptr()), 255)
        .is_ok()
    {
        return String::from_utf8_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(255)])
            .into_owned();
    }
    String::new()
}

// Persist identities, never offsets: Windows changes command numbers each time.
#[derive(serde::Serialize)]
struct ShellEntry {
    label: String,
    verb: String,
    submenu: bool,
    #[serde(skip)]
    index: i32,
    #[serde(skip)]
    command: u32,
}
unsafe fn entries(menu: HMENU, shell: &IContextMenu) -> Vec<ShellEntry> {
    // Some providers fill placeholders only when the top-level menu opens.
    if let Ok(handler) = shell.cast::<IContextMenu2>() {
        let _ = handler.HandleMenuMsg(WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(0));
    }
    let mut entries = Vec::new();
    for i in 0..GetMenuItemCount(Some(menu)) {
        let state = GetMenuState(menu, i as u32, MF_BYPOSITION);
        let mut text = [0u16; 512];
        let len = GetMenuStringW(menu, i as u32, Some(&mut text), MF_BYPOSITION);
        if len <= 0 || len >= 511 || state & (MF_DISABLED.0 | MF_GRAYED.0) != 0 {
            continue;
        }
        let label = String::from_utf16_lossy(&text[..len as usize])
            .split('\t')
            .next()
            .unwrap_or("")
            .replace('&', "")
            .trim()
            .to_string();
        if label.is_empty() {
            continue;
        }
        let command = GetMenuItemID(menu, i);
        let submenu = !GetSubMenu(menu, i).is_invalid();
        let verb = if submenu {
            String::new()
        } else if (1..FIRST_APP as u32).contains(&command) {
            verb_for(shell, command - 1)
        } else {
            continue;
        };
        if route(&verb).is_some() || verb.eq_ignore_ascii_case("properties") {
            continue;
        }
        entries.push(ShellEntry {
            label,
            verb,
            submenu,
            index: i,
            command,
        });
    }
    entries
}

unsafe fn show_menu(
    hwnd: HWND,
    paths: &[String],
    dir: Option<&str>,
    items: &[MenuItem],
    custom: bool,
    selected: Option<(String, String, bool)>,
    list: Option<bool>,
) -> Response<String> {
    let _apartment = Apartment::enter()?;
    let shell = if custom {
        None
    } else {
        Some(context(hwnd, paths, dir)?)
    };
    let menu = OwnedMenu(CreatePopupMenu().map_err(error)?);
    if let Some(s) = &shell {
        s.QueryContextMenu(
            menu.0,
            0,
            1,
            FIRST_APP as u32 - 1,
            CMF_NORMAL | CMF_CANRENAME,
        )
        .ok()
        .map_err(error)?;
        if list == Some(true) {
            return serde_json::to_string(&entries(menu.0, s)).map_err(error);
        }
        if !items.is_empty() {
            AppendMenuW(menu.0, MF_SEPARATOR, 0, None).map_err(error)?;
        }
    }
    let mut popup = menu.0;
    let mut direct = None;
    if let (Some((label, verb, submenu)), Some(s)) = (selected, shell.as_ref()) {
        let choices = entries(menu.0, s);
        let mut matching = choices
            .iter()
            .filter(|e| e.label == label && e.verb == verb && e.submenu == submenu);
        let item = matching
            .next()
            .ok_or("此 Windows 功能已不可用，請開啟完整選單")?;
        if matching.next().is_some() {
            return Err("找到同名功能，請從 Windows 原生選單選取".into());
        }
        if submenu {
            popup = GetSubMenu(menu.0, item.index);
        } else {
            direct = Some(item.command as usize);
        }
    }
    let mut commands = Vec::new();
    append_items(menu.0, items, &mut commands)?;
    let hook = MenuHook(
        shell.as_ref().and_then(|m| m.cast().ok()),
        shell.as_ref().and_then(|m| m.cast().ok()),
    );
    let mut pt = POINT::default();
    GetCursorPos(&mut pt).map_err(error)?;
    let addr = &hook as *const MenuHook as usize;
    let hooked = SetWindowSubclass(hwnd, Some(menu_message), addr, addr).as_bool();
    let _ = SetForegroundWindow(hwnd);
    let cmd = if let Some(id) = direct {
        id
    } else {
        TrackPopupMenuEx(
            popup,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
        .0 as usize
    };
    if hooked {
        let _ = RemoveWindowSubclass(hwnd, Some(menu_message), addr);
    }
    if cmd == 0 {
        return Ok(String::new());
    }
    if cmd >= FIRST_APP {
        return commands
            .get(cmd - FIRST_APP)
            .cloned()
            .ok_or_else(|| "未知選項".into());
    }
    if let Some(s) = shell {
        let name = verb_for(&s, (cmd - 1) as u32);
        if let Some(action) = route(&name) {
            return Ok(action.to_string());
        }
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd,
            lpVerb: PCSTR((cmd - 1) as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        s.InvokeCommand(&info).map_err(error)?;
    }
    Ok(String::new())
}
#[tauri::command]
pub async fn native_menu(
    window: WebviewWindow,
    paths: Vec<String>,
    dir: Option<String>,
    items: Vec<MenuItem>,
    custom: bool,
    selected: Option<(String, String, bool)>,
    list: Option<bool>,
) -> Response<String> {
    if paths.iter().any(|p| !allowed(p)) || dir.as_ref().is_some_and(|d| !allowed(d)) {
        return Err("無效位置".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let result = owner.hwnd().map_err(error).and_then(|h| unsafe {
                show_menu(h, &paths, dir.as_deref(), &items, custom, selected, list)
            });
            let _ = tx.send(result);
        })
        .map_err(error)?;
    rx.await.map_err(error)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_flattened_folder_padding_from_alpha_and_normal_covers() {
        let mut data = [0u8; 36];
        data[16] = 200;
        assert!(black_padding(&data, 3));
        for p in data.chunks_exact_mut(4) {
            p[3] = 255;
        }
        assert!(black_padding(&data, 3));
        data[3] = 0;
        assert!(!black_padding(&data, 3));
        data[3] = 255;
        data[32] = 180;
        assert!(!black_padding(&data, 3));
    }
    #[test]
    fn shell_commands_are_routed_once() {
        for name in ["Cut", "copy", "Paste", "Delete", "Rename", "Undo", "Redo"] {
            assert!(route(name).is_some())
        }
        assert!(route("vendor-command").is_none());
        assert!(!allowed(r"C:\docs\.CTP\metadata.json"));
        assert!(!allowed(r"C:\docs\..\file"));
    }
    #[test]
    fn read_real_shell_menu_and_icon_without_invoking_commands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("測試.txt");
        std::fs::write(&path, "a").unwrap();
        let path = path.to_string_lossy().into_owned();
        let _sta = Apartment::enter().unwrap();
        let data = image_for(&path, 32, true).unwrap();
        assert!(data.starts_with("data:image/png;base64,"));
        unsafe {
            let sub = dir.path().join("子目錄");
            std::fs::create_dir(&sub).unwrap();
            let x = dir.path().join("2.txt");
            let y = sub.join("3.txt");
            for f in [&x, &y] {
                std::fs::write(f, "B").unwrap();
            }
            let parent = dir.path().to_string_lossy();
            let x = x.to_string_lossy().into_owned();
            let y = y.to_string_lossy().into_owned();
            for paths in [
                vec![path.clone()],
                vec![path.clone(), x],
                vec![path, y],
                vec![sub.to_string_lossy().into_owned()],
                vec![],
            ] {
                let shell = context(HWND::default(), &paths, Some(&parent)).unwrap();
                let m = OwnedMenu(CreatePopupMenu().unwrap());
                let result = shell.QueryContextMenu(
                    m.0,
                    0,
                    1,
                    FIRST_APP as u32 - 1,
                    CMF_NORMAL | CMF_CANRENAME,
                );
                assert!(result.is_ok());
                let available = entries(m.0, &shell);
                assert!(available.iter().all(|e| !e.label.is_empty()
                    && (e.submenu || (1..FIRST_APP as u32).contains(&e.command))));
                let verbs: Vec<_> = (0..GetMenuItemCount(Some(m.0)))
                    .filter_map(|n| {
                        let id = GetMenuItemID(m.0, n);
                        if (1..0x6000).contains(&id) {
                            route(&verb_for(&shell, id - 1))
                        } else {
                            None
                        }
                    })
                    .collect();
                if !paths.is_empty() {
                    assert!(verbs.contains(&"copy"));
                }
            }
        }
    }
}
