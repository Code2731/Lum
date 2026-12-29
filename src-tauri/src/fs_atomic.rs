//! 원자적 파일 쓰기 헬퍼.
//!
//! `fs::write`는 쓰는 도중 크래시/전원 차단 시 파일을 잘린 상태로 남긴다.
//! 설정·메모리·히스토리·LoRA 인덱스처럼 "조용한 데이터 유실"이 치명적인 파일은
//! 임시 파일에 쓰고 fsync한 뒤 rename으로 교체한다.
//!
//! Unix에서는 임시 파일을 0600으로 생성해 API 키/토큰이 같은 머신의 다른 사용자에게
//! 노출되지 않게 한다.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static WRITE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temp_path(path: &Path) -> PathBuf {
    let seq = WRITE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("store");
    path.with_file_name(format!(".{name}.tmp-{}-{seq}", std::process::id()))
}

/// 같은 디렉터리의 임시 파일에 쓰고 fsync한 뒤 rename으로 원자 교체.
pub fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = temp_path(path);
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        // Unix: 0600 — 비밀/설정 파일의 기본 권한 노출 방지.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// 기존 파일 권한을 보존(신규 파일은 Unix 0600)하며 원자 교체.
/// 워크스페이스 소스 편집에 사용해 쓰기 도중 크래시로 파일이 잘리지 않게 한다.
pub fn atomic_write_preserve_permissions(path: &Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    let existing_permissions = std::fs::metadata(path).ok().map(|m| m.permissions());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = temp_path(path);
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms =
                existing_permissions.unwrap_or_else(|| std::fs::Permissions::from_mode(0o600));
            let _ = file.set_permissions(perms);
        }
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// 문자열 편의 버전.
pub fn atomic_write_str(path: &Path, data: &str) -> std::io::Result<()> {
    atomic_write(path, data.as_bytes())
}

/// 같은 디렉터리 안에서 충돌하지 않는 임시 파일 경로(숨김 이름)를 만든다.
pub fn temp_sibling_path(path: &Path, tag: &str) -> PathBuf {
    let seq = WRITE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download");
    path.with_file_name(format!(".{name}.{tag}-{}-{seq}", std::process::id()))
}

/// 동기 버전: 기존 파일/심볼릭 링크를 덮어쓰지 않는 새 파일 생성(Unix 0600).
pub fn create_private_new_file_sync(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// 기존 파일/심볼릭 링크를 덮어쓰지 않는 새 임시 파일을 만든다(Unix 0600).
pub async fn create_private_new_file(path: &Path) -> std::io::Result<tokio::fs::File> {
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    options.open(path).await
}

/// 파일을 `max_bytes` 상한 내에서만 읽어 UTF-8 문자열로 반환한다.
/// metadata 검사 후 `read_to_string`하는 방식과 달리 파일이 커지는 TOCTOU에도
/// 상한+1바이트만 읽으므로 메모리 소진을 막는다.
pub fn read_text_limited(path: &Path, max_bytes: u64) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut buf = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("파일이 너무 큽니다 (상한 {max_bytes} bytes)"),
        ));
    }
    String::from_utf8(buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// 디렉터리를 생성하고 Unix에서는 소유자 전용(0700)으로 제한한다.
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// 파일 권한을 Unix에서 소유자 전용(0600)으로 제한한다. Windows에서는 no-op.
pub fn restrict_file_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "lum_atomic_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn atomic_write_교체_및_잔여_없음() {
        let dir = temp_dir("write");
        let path = dir.join("store.json");
        atomic_write_str(&path, "first").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        atomic_write_str(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        // 임시 파일이 남지 않아야 한다.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_부모_디렉터리_생성() {
        let dir = temp_dir("parent");
        let path = dir.join("nested").join("a.json");
        atomic_write_str(&path, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_preserve_permissions_기존_권한_보존() {
        let dir = temp_dir("preserve");
        let path = dir.join("lib.rs");
        std::fs::write(&path, "old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        }
        atomic_write_preserve_permissions(&path, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }

        let new_file = dir.join("created.rs");
        atomic_write_preserve_permissions(&new_file, b"fresh").unwrap();
        assert_eq!(std::fs::read_to_string(&new_file).unwrap(), "fresh");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&new_file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn temp_sibling_path와_create_private_new_file은_새_파일만_허용한다() {
        let dir = temp_dir("temp_new");
        let target = dir.join("model.bin");
        let a = temp_sibling_path(&target, "lum-part");
        let b = temp_sibling_path(&target, "lum-part");
        assert_ne!(a, b);
        assert_eq!(a.parent(), target.parent());

        let file = create_private_new_file(&a).await.unwrap();
        drop(file);
        let err = create_private_new_file(&a).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&a).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_text_limited_는_상한과_utf8을_검사한다() {
        let dir = temp_dir("limited");
        let path = dir.join("text.txt");
        std::fs::write(&path, "한글").unwrap(); // UTF-8 6 bytes
        assert_eq!(read_text_limited(&path, 6).unwrap(), "한글");
        let err = read_text_limited(&path, 5).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("너무 큽니다"), "{err}");

        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(read_text_limited(&path, 16).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn private_헬퍼가_디렉터리와_파일을_생성한다() {
        let dir = temp_dir("private");
        let secret_dir = dir.join("secret");
        ensure_private_dir(&secret_dir).unwrap();
        let file = secret_dir.join("backup.txt");
        std::fs::write(&file, "secret").unwrap();
        restrict_file_permissions(&file).unwrap();
        let atomic = secret_dir.join("atomic.json");
        atomic_write_str(&atomic, "{}").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&secret_dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(
                std::fs::metadata(&atomic).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
