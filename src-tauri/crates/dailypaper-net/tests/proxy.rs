use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU8, Ordering},
};

use dailypaper_net::{ProxySettings, SharedClient};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn start_fake_proxy(body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 2048];
            while let Ok(count) = stream.read(&mut chunk).await {
                if count == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..count]);
                if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&buffer);
            if let Some(line) = request.lines().next() {
                recorded.lock().unwrap().push(line.to_owned());
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    (format!("http://{address}"), requests)
}

fn proxy_settings(proxy: Option<String>) -> ProxySettings {
    ProxySettings {
        http_proxy: proxy.clone(),
        https_proxy: proxy,
        all_proxy: None,
        no_proxy: None,
    }
}

#[tokio::test]
async fn shared_client_follows_live_proxy_switches() {
    let (proxy_a, requests_a) = start_fake_proxy("proxy-a").await;
    let (proxy_b, requests_b) = start_fake_proxy("proxy-b").await;
    let mode = Arc::new(AtomicU8::new(1));
    let source_mode = Arc::clone(&mode);
    let client = SharedClient::with_source(
        move || {
            if source_mode.load(Ordering::SeqCst) == 1 {
                proxy_settings(Some(proxy_a.clone()))
            } else {
                proxy_settings(Some(proxy_b.clone()))
            }
        },
        |builder| builder,
    );

    let first = client
        .client()
        .get("http://example.invalid/work")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(first, "proxy-a");
    assert!(
        requests_a
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("http://example.invalid/work"))
    );

    mode.store(2, Ordering::SeqCst);
    let second = client
        .client()
        .get("http://example.invalid/work")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(second, "proxy-b");
    assert!(
        requests_b
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("http://example.invalid/work"))
    );
}
