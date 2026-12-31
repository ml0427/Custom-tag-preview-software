use crate::storage::ensure_ctp;
use anyhow::{ensure, Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::GenericImageView;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use tempfile::NamedTempFile;

const THUMBNAIL_MAX_WIDTH: u32 = 320;
const JPEG_QUALITY: u8 = 82;

pub enum Thumbnail {
    Token(String),
    Inline(Vec<u8>),
}

#[derive(Clone)]
struct CacheEntry {
    path: PathBuf,
    version: [u8; 32],
}

fn registry() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

fn version(path: &Path, cover: Option<&str>) -> Result<[u8; 32]> {
    let metadata = fs::metadata(path)?;
    ensure!(metadata.is_file(), "找不到檔案");
    let mtime = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos();
    let name = path.file_name().context("無效的檔案路徑")?;
    Ok(Sha256::digest(serde_json::to_vec(&(
        name.to_string_lossy(),
        metadata.len(),
        mtime,
        cover,
    ))?)
    .into())
}

// Windows junctions and links must not redirect reads or writes outside .ctp.
fn plain(path: &Path, directory: bool) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }
}

fn read_cache(entry: &CacheEntry) -> Option<Vec<u8>> {
    let cache = entry.path.parent()?;
    if !plain(cache.parent()?, true) || !plain(cache, true) || !plain(&entry.path, false) {
        return None;
    }
    let data = fs::read(&entry.path).ok()?;
    if !data.starts_with(APP_HEADER) || data.len() <= APP_HEADER.len() + 32 {
        return None;
    }
    let (stamp, body) = data[APP_HEADER.len()..].split_at(32);
    if stamp != digest(&entry.version, body) || !body.starts_with(&[0xff]) {
        return None;
    }
    Some(data)
}

// One regular JPEG per filename, including a version + integrity stamp in a
// private APP15 segment. A single rename commits the image and stamp together.
// The length field covers itself, the four-byte marker and the 32-byte digest.
const APP_HEADER: &[u8] = b"\xff\xd8\xff\xef\x00\x26CTP1";

fn digest(version: &[u8; 32], jpeg_after_soi: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(version)
        .chain_update(jpeg_after_soi)
        .finalize()
        .into()
}

fn persist(dir: &Path, entry: &CacheEntry, jpeg: &[u8]) -> Result<()> {
    let folder = ensure_ctp(dir)?;
    ensure!(plain(&folder, true), "無法存取縮圖資料夾");
    let cache_dir = folder.join("thumbnails");
    if !cache_dir.exists() {
        match fs::create_dir(&cache_dir) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
    }
    ensure!(plain(&cache_dir, true), "無法存取縮圖資料夾");
    ensure!(
        !entry.path.exists() || plain(&entry.path, false),
        "縮圖路徑無效"
    );
    let target = crate::storage::write_target(&entry.path)?;
    let mut tmp = NamedTempFile::new_in(target.parent().context("無效縮圖路徑")?)?;
    tmp.write_all(APP_HEADER)?;
    tmp.write_all(&digest(&entry.version, &jpeg[2..]))?;
    tmp.write_all(&jpeg[2..])?;
    tmp.flush()?;
    tmp.persist(&target).map_err(|error| error.error)?;
    Ok(())
}

fn issue(entry: CacheEntry) -> Result<Thumbnail> {
    // The path names a particular copy in this session only. The JPEG itself
    // depends solely on its source's relative name, size, mtime and cover.
    let token = format!(
        "{:x}",
        Sha256::new()
            .chain_update(entry.path.as_os_str().as_encoded_bytes())
            .chain_update(entry.version)
            .finalize()
    );
    registry()
        .lock()
        .map_err(|_| anyhow::anyhow!("縮圖索引無法使用"))?
        .insert(token.clone(), entry);
    Ok(Thumbnail::Token(token))
}

pub fn serve(token: &str) -> Option<Vec<u8>> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let entry = registry().lock().ok()?.get(token)?.clone();
    read_cache(&entry)
}

fn cache_for(path: &Path, cover: Option<&str>) -> Result<CacheEntry> {
    let name = path.file_name().context("無效的檔案路徑")?;
    let filename = format!("{:x}.jpg", Sha256::digest(name.as_encoded_bytes()));
    Ok(CacheEntry {
        path: path
            .parent()
            .context("缺少上層目錄")?
            .join(".ctp/thumbnails")
            .join(filename),
        version: version(path, cover)?,
    })
}

/// Reuse the already encoded JPEG, stamping it for the actual final name
/// and timestamp, even when the destination volume has lower time precision.
pub(crate) fn take_copy(path: &Path, cover: Option<&str>) -> Option<Vec<u8>> {
    let bytes = read_cache(&cache_for(path, cover).ok()?)?;
    let mut jpeg = vec![0xff, 0xd8];
    jpeg.extend_from_slice(&bytes[APP_HEADER.len() + 32..]);
    Some(jpeg)
}
pub(crate) fn put_copy(path: &Path, cover: Option<&str>, bytes: Option<&[u8]>) -> Result<()> {
    let entry = cache_for(path, cover)?;
    let dir = path.parent().context("缺少上層目錄")?;
    if let Some(jpeg) = bytes {
        persist(dir, &entry, jpeg)?;
    } else if read_cache(&entry).is_some() {
        // A same-name replacement can have the same length and timestamp.
        fs::remove_file(&entry.path)?;
    }
    Ok(())
}

#[cfg(test)]
pub fn get_or_create(
    path: &Path,
    cover: Option<&str>,
    source: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Thumbnail> {
    get_or_create_with_policy(
        &crate::policy::FolderPolicy::managed_fixture(path.parent().unwrap()),
        path,
        cover,
        source,
    )
}

pub fn get_or_create_with_policy(
    policy: &crate::policy::FolderPolicy,
    path: &Path,
    cover: Option<&str>,
    source: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Thumbnail> {
    let dir = path.parent().context("找不到檔案所屬目錄")?;
    let name = path.file_name().context("無效的檔案路徑")?;
    let key = format!("{:x}.jpg", Sha256::digest(name.as_encoded_bytes()));
    let entry = CacheEntry {
        path: dir.join(".ctp").join("thumbnails").join(key),
        version: version(path, cover)?,
    };
    if read_cache(&entry).is_some() {
        return issue(entry);
    }
    let data = encode_thumbnail_jpeg(&source()?)?;
    ensure!(
        entry.version == version(path, cover)?,
        "檔案已變更，請重新整理"
    );
    // A read-only drive is still browsable. Do not create an AppData copy.
    if policy
        .write_cache(dir, || persist(dir, &entry, &data))
        .is_err()
    {
        return Ok(Thumbnail::Inline(data));
    }
    issue(entry)
}

fn encode_thumbnail_jpeg(source_image: &[u8]) -> Result<Vec<u8>> {
    let image =
        image::load_from_memory(source_image).context("failed to decode thumbnail source")?;
    let (width, height) = image.dimensions();
    let thumbnail = if width > THUMBNAIL_MAX_WIDTH {
        let target_height =
            ((height as f64 * THUMBNAIL_MAX_WIDTH as f64 / width as f64).round() as u32).max(1);
        image.resize(THUMBNAIL_MAX_WIDTH, target_height, FilterType::Lanczos3)
    } else {
        image
    };
    let rgb = thumbnail.to_rgb8();
    let mut encoded = Vec::new();
    JpegEncoder::new_with_quality(&mut encoded, JPEG_QUALITY).encode_image(&rgb)?;
    Ok(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
    use std::io::Cursor;
    use tempfile::tempdir;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let image = ImageBuffer::from_pixel(width, height, Rgba([120, 80, 40, 255]));
        let mut data = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
            .unwrap();
        data
    }

    fn token(result: Result<Thumbnail>) -> String {
        match result.unwrap() {
            Thumbnail::Token(key) => key,
            Thumbnail::Inline(_) => panic!("expected a persisted thumbnail"),
        }
    }

    #[test]
    fn long_paths_persist_metadata_and_reuse_cache() -> Result<()> {
        let root = tempdir()?;
        let mut dir = root.path().to_owned();
        for _ in 0..6 {
            dir.push("長路徑".repeat(15));
        }
        fs::create_dir_all(&dir)?;
        let path = dir.join("作品.zip");
        fs::write(&path, b"archive")?;
        let key = token(get_or_create(&path, None, || Ok(png_bytes(10, 10))));
        assert!(serve(&key).is_some());
        assert_eq!(
            key,
            token(get_or_create(&path, None, || panic!("cache miss")))
        );
        let target = dir.join(".ctp/metadata.json");
        let mut data = crate::storage::Metadata::default();
        crate::storage::atomic_json(&target, &data)?;
        data.folder.category = Some("更新".into());
        crate::storage::atomic_json(&target, &data)?;
        assert_eq!(
            crate::storage::read_metadata(&dir)?
                .folder
                .category
                .as_deref(),
            Some("更新")
        );
        Ok(())
    }

    #[test]
    fn write_thumbnail_cache_resizes_and_encodes_jpeg() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("漫畫.zip");
        fs::write(&path, b"archive").unwrap();
        let key = token(get_or_create(&path, None, || Ok(png_bytes(1200, 800))));
        let cached = serve(&key).unwrap();
        assert!(cached.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!(
            image::load_from_memory(&cached).unwrap().dimensions(),
            (320, 213)
        );
        assert!(!dir.path().join(".ctp/metadata.json").exists());
        assert!(serve("../invalid").is_none());
        assert!(serve(&"0".repeat(64)).is_none());
    }

    #[test]
    fn invalid_cache_rebuilt_and_old_tokens_invalidated_on_change() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("book.zip");
        fs::write(&path, b"archive").unwrap();
        let first = token(get_or_create(&path, None, || Ok(png_bytes(100, 100))));
        let entry = registry().lock().unwrap()[&first].clone();
        fs::write(&entry.path, b"bad").unwrap();
        assert!(serve(&first).is_none());
        token(get_or_create(&path, None, || Ok(png_bytes(100, 100))));
        assert!(serve(&first).is_some());
        let next = token(get_or_create(&path, Some("2.png"), || {
            Ok(png_bytes(120, 120))
        }));
        assert!(serve(&first).is_none());
        assert_eq!(
            image::load_from_memory(&serve(&next).unwrap())
                .unwrap()
                .width(),
            120
        );
        fs::write(&path, b"new archive").unwrap();
        token(get_or_create(&path, Some("2.png"), || {
            Ok(png_bytes(80, 80))
        }));
        assert!(serve(&next).is_none());
        assert_eq!(
            fs::read_dir(entry.path.parent().unwrap()).unwrap().count(),
            1
        );
    }

    #[test]
    fn moved_cache_hit_never_reads_source_image() {
        let temp = tempdir().unwrap();
        let before = temp.path().join("before");
        let after = temp.path().join("after");
        fs::create_dir(&before).unwrap();
        let path = before.join("book.zip");
        fs::write(&path, b"zip").unwrap();
        let first = token(get_or_create(&path, Some("cover"), || {
            Ok(png_bytes(64, 40))
        }));
        fs::rename(&before, &after).unwrap();
        let next = token(get_or_create(
            &after.join("book.zip"),
            Some("cover"),
            || panic!("cache miss"),
        ));
        assert_ne!(first, next);
        assert!(serve(&next).is_some());
    }

    #[test]
    fn nonwritable_cache_uses_memory_only() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("book.jpg");
        fs::write(&path, b"image").unwrap();
        fs::write(temp.path().join(".ctp"), b"reserved").unwrap();
        let result = get_or_create(&path, None, || Ok(png_bytes(80, 80))).unwrap();
        let Thumbnail::Inline(bytes) = result else {
            panic!("expected inline image");
        };
        assert!(image::load_from_memory(&bytes).is_ok());
        assert_eq!(fs::read(temp.path().join(".ctp")).unwrap(), b"reserved");
    }
}
