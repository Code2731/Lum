//! AI 백엔드 호출용 HTTP 클라이언트 공용 설정.

use std::time::Duration;

/// AI 백엔드(로컬/LAN/클라우드) 호출용 reqwest 빌더.
///
/// `validate_ai_base_url`로 초기 URL의 메타데이터/SSRF를 막아도, 악성 백엔드가
/// 302 등으로 클라우드 메타데이터·내부 주소로 리다이렉트하면 기본 reqwest 정책이
/// 이를 추적한다. AI 클라이언트는 리다이렉트를 따르지 않도록 고정한다.
pub fn ai_client_builder(timeout: Duration) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn ai_client_builder_는_리다이렉트를_따르지_않는다() {
        // 리다이렉트 대상이 될 서버 — 요청이 도달하면 안 된다.
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target.local_addr().unwrap();

        // 302로 target을 가리키는 서버.
        let redirector = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirector_addr = redirector.local_addr().unwrap();
        let redirect_task = tokio::spawn(async move {
            if let Ok((mut socket, _)) = redirector.accept().await {
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{target_addr}/final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        let client = ai_client_builder(Duration::from_secs(2))
            .build()
            .expect("client should build");
        let res = client
            .get(format!("http://{redirector_addr}/start"))
            .send()
            .await
            .expect("redirect response should be returned as-is");
        assert_eq!(res.status().as_u16(), 302);

        let followed = tokio::time::timeout(Duration::from_millis(200), target.accept()).await;
        assert!(
            followed.is_err(),
            "리다이렉트 대상으로 요청이 추적되면 안 됩니다"
        );

        redirect_task.abort();
    }
}
