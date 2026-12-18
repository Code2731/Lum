//! 웹뷰 내비게이션 가드.
//!
//! 앱이 제공하는 origin 외의 페이지로 웹뷰가 이동하지 못하게 차단한다.
//! 프론트엔드 XSS/외부 링크 처리 누락 시에도 원격 페이지가 앱 웹뷰에 로드되어
//! 상태를 잃거나 공격 표면이 넓어지는 것을 막는 방어 심층화 계층이다.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime, Url,
};

/// 허용 origin 판정. `allow_dev_server`는 디버그 빌드에서 Vite dev 서버(1420)만 연다.
pub fn is_allowed_app_url_for(url: &Url, allow_dev_server: bool) -> bool {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    match url.scheme() {
        // macOS/Linux 프로덕션 앱 origin.
        "tauri" => host == "localhost",
        // Windows 프로덕션 앱 origin.
        "http" | "https" if host == "tauri.localhost" => true,
        // 개발 빌드의 Vite dev 서버 (devUrl: http://127.0.0.1:1420).
        "http"
            if allow_dev_server
                && url.port() == Some(1420)
                && (host == "127.0.0.1" || host == "localhost") =>
        {
            true
        }
        _ => false,
    }
}

/// 현재 빌드 기준 허용 origin 판정.
pub fn is_allowed_app_url(url: &Url) -> bool {
    is_allowed_app_url_for(url, cfg!(debug_assertions))
}

/// 앱 창 네비게이션을 앱 origin으로 제한하는 Tauri 플러그인.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation_guard")
        .on_navigation(|_webview, url| is_allowed_app_url(url))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Url {
        raw.parse()
            .unwrap_or_else(|e| panic!("invalid test url {raw}: {e}"))
    }

    #[test]
    fn 앱_origin은_허용한다() {
        for raw in [
            "tauri://localhost",
            "tauri://localhost/",
            "tauri://localhost/index.html",
            "http://tauri.localhost",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/app",
        ] {
            assert!(
                is_allowed_app_url_for(&parse(raw), false),
                "허용되어야 함: {raw}"
            );
        }
    }

    #[test]
    fn 개발_서버는_디버그에서만_허용한다() {
        for raw in ["http://127.0.0.1:1420/", "http://localhost:1420/"] {
            assert!(
                is_allowed_app_url_for(&parse(raw), true),
                "디버그 개발 서버 허용: {raw}"
            );
            assert!(
                !is_allowed_app_url_for(&parse(raw), false),
                "프로덕션 개발 서버 거부: {raw}"
            );
        }
        for raw in [
            "http://127.0.0.1:3000/",
            "https://127.0.0.1:1420/",
            "http://192.168.0.10:1420/",
        ] {
            assert!(
                !is_allowed_app_url_for(&parse(raw), true),
                "개발 서버가 아니면 거부: {raw}"
            );
        }
    }

    #[test]
    fn 외부_origin과_위장_호스트는_차단한다() {
        for raw in [
            "https://example.com",
            "http://example.com",
            "https://tauri.localhost.evil.com/",
            "https://evil-tauri.localhost/",
            "http://tauri.localhost@evil.com/",
            "http://evil.com/?next=http://tauri.localhost",
            "tauri://evil",
            "tauri://localhost.evil.com/",
            "http://evil.com:1420/",
        ] {
            assert!(
                !is_allowed_app_url_for(&parse(raw), false),
                "차단되어야 함: {raw}"
            );
            assert!(
                !is_allowed_app_url_for(&parse(raw), true),
                "디버그에서도 차단: {raw}"
            );
        }
    }

    #[test]
    fn 위험_스킴은_차단한다() {
        for raw in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,%3Cscript%3Ealert(1)%3C/script%3E",
            "vbscript:msgbox(1)",
            "about:blank",
            "asset://localhost/etc/passwd",
        ] {
            assert!(
                !is_allowed_app_url_for(&parse(raw), true),
                "차단되어야 함: {raw}"
            );
        }
    }
}
