use std::net::SocketAddr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU8, Ordering},
};
use std::time::Duration;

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
            let line = request.lines().next().unwrap_or_default().to_owned();
            recorded.lock().unwrap().push(line.clone());
            let response = if line.starts_with("CONNECT ") {
                "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned()
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
            };
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    (format!("http://{address}"), requests)
}

async fn start_http_target(body: &'static str) -> (SocketAddr, Arc<Mutex<usize>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(0usize));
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
            *recorded.lock().unwrap() += 1;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    (address, requests)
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

#[tokio::test]
async fn shared_client_bypasses_loopback_when_proxy_enabled() {
    let (target_address, target_hits) = start_http_target("direct").await;
    let (proxy_url, proxy_requests) = start_fake_proxy("proxied").await;
    let client = SharedClient::with_source(
        move || proxy_settings(Some(proxy_url.clone())),
        |builder| builder.timeout(Duration::from_secs(2)),
    );

    let body = client
        .client()
        .get(format!("http://{target_address}/loopback"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert_eq!(body, "direct");
    assert_eq!(*target_hits.lock().unwrap(), 1);
    assert!(
        proxy_requests.lock().unwrap().is_empty(),
        "loopback request must bypass proxy: {:?}",
        proxy_requests.lock().unwrap()
    );
}

#[tokio::test]
async fn shared_client_honors_wildcard_no_proxy_entries() {
    let (target_address, target_hits) = start_http_target("direct").await;
    let (proxy_url, proxy_requests) = start_fake_proxy("proxied").await;
    let settings = ProxySettings {
        http_proxy: Some(proxy_url.clone()),
        https_proxy: Some(proxy_url),
        all_proxy: None,
        no_proxy: Some("localhost; *.direct.test; 192.168.*".to_owned()),
    };
    let client = SharedClient::with_source(
        move || settings.clone(),
        move |builder| {
            builder
                .resolve("api.direct.test", target_address)
                .timeout(Duration::from_secs(2))
        },
    );

    let body = client
        .client()
        .get(format!(
            "http://api.direct.test:{}/work",
            target_address.port()
        ))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert_eq!(body, "direct");
    assert_eq!(*target_hits.lock().unwrap(), 1);
    assert!(
        proxy_requests.lock().unwrap().is_empty(),
        "NO_PROXY target must bypass proxy: {:?}",
        proxy_requests.lock().unwrap()
    );
}

#[tokio::test]
async fn shared_client_bypasses_all_hosts_when_no_proxy_is_wildcard() {
    let (target_address, target_hits) = start_http_target("direct").await;
    let (proxy_url, proxy_requests) = start_fake_proxy("proxied").await;
    let settings = ProxySettings {
        http_proxy: Some(proxy_url.clone()),
        https_proxy: Some(proxy_url),
        all_proxy: None,
        no_proxy: Some("*".to_owned()),
    };
    let client = SharedClient::with_source(
        move || settings.clone(),
        move |builder| {
            builder
                .resolve("api.direct.test", target_address)
                .timeout(Duration::from_secs(2))
        },
    );

    let body = client
        .client()
        .get(format!(
            "http://api.direct.test:{}/work",
            target_address.port()
        ))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert_eq!(body, "direct");
    assert_eq!(*target_hits.lock().unwrap(), 1);
    assert!(
        proxy_requests.lock().unwrap().is_empty(),
        "NO_PROXY=* must bypass proxy: {:?}",
        proxy_requests.lock().unwrap()
    );
}

#[tokio::test]
async fn shared_client_routes_http_and_https_to_their_configured_proxies() {
    let (http_proxy_url, http_requests) = start_fake_proxy("http-proxy").await;
    let (https_proxy_url, https_requests) = start_fake_proxy("https-proxy").await;
    let client = SharedClient::with_source(
        move || ProxySettings {
            http_proxy: Some(http_proxy_url.clone()),
            https_proxy: Some(https_proxy_url.clone()),
            all_proxy: None,
            no_proxy: None,
        },
        |builder| builder.timeout(Duration::from_secs(2)),
    );

    let body = client
        .client()
        .get("http://example.invalid/http")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "http-proxy");

    let result = client
        .client()
        .get("https://example.invalid/secure")
        .send()
        .await;
    assert!(result.is_err(), "fake HTTPS proxy rejects CONNECT with 502");

    let https_lines = https_requests.lock().unwrap();
    assert!(
        https_lines
            .iter()
            .any(|line| line.starts_with("CONNECT example.invalid:443 ")),
        "HTTPS request must reach the HTTPS proxy: {https_lines:?}"
    );
    assert!(
        http_requests
            .lock()
            .unwrap()
            .iter()
            .all(|line| !line.starts_with("CONNECT ")),
        "HTTPS request must not use the HTTP-only proxy"
    );
}
