//! AI 백엔드 호출용 HTTP 클라이언트 공용 설정.

use futures_util::StreamExt;
use std::time::Duration;

/// 스트리밍 다운로드 완료 후 Content-Length와 실제 수신량을 비교한다.
/// 길이가 0이거나 헤더가 없으면 검증을 생략한다.
pub fn verify_download_complete(downloaded: u64, expected: Option<u64>) -> Result<(), String> {
    match expected {
        Some(total) if total > 0 && downloaded != total => Err(format!(
            "다운로드가 불완전합니다 ({downloaded}/{total} bytes)"
        )),
        _ => Ok(()),
    }
}

/// 응답 본문을 상한 내에서만 스트림으로 읽는다.
/// Content-Length가 없거나 거짓이어도 메모리 소진을 막는다.
pub async fn read_limited_bytes(
    response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, String> {
    if let Some(len) = response.content_length() {
        if len > limit as u64 {
            return Err(format!(
                "응답이 너무 큽니다 ({len} bytes, 상한 {limit} bytes)"
            ));
        }
    }
    let mut stream = response.bytes_stream();
    let mut buf = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("응답 본문 읽기 실패: {e}"))?;
        if buf.len().saturating_add(chunk.len()) > limit {
            return Err(format!("응답이 너무 큽니다 (상한 {limit} bytes)"));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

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

    #[tokio::test]
    async fn read_limited_bytes_는_청크_응답_상한을_강제한다() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    // Content-Length 없이 Connection: close로 64바이트 본문 전송.
                    let body = "x".repeat(64);
                    let response = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{body}");
                    let _ = socket.write_all(response.as_bytes()).await;
                }
            }
        });

        let client = ai_client_builder(Duration::from_secs(2))
            .build()
            .expect("client should build");
        let res = client
            .get(format!("http://{addr}/skill.md"))
            .send()
            .await
            .expect("response should arrive");
        let err = read_limited_bytes(res, 16)
            .await
            .expect_err("상한 초과 응답은 거부되어야 함");
        assert!(err.contains("너무 큽니다"), "{err}");

        let res = client
            .get(format!("http://{addr}/skill.md"))
            .send()
            .await
            .expect("second response should arrive");
        let body = read_limited_bytes(res, 128).await.unwrap();
        assert_eq!(body.len(), 64);

        server.await.ok();
    }

    #[test]
    fn verify_download_complete_는_길이_불일치를_거부한다() {
        assert!(verify_download_complete(100, Some(100)).is_ok());
        assert!(verify_download_complete(100, None).is_ok());
        assert!(verify_download_complete(100, Some(0)).is_ok());
        let err = verify_download_complete(90, Some(100)).unwrap_err();
        assert!(err.contains("불완전"), "{err}");
    }
}
