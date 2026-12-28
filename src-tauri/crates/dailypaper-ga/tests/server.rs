mod support;

use std::net::{Ipv4Addr, SocketAddr};

use dailypaper_ga::{GaConfig, LoopbackServer, ServerEvent};
use tokio::net::TcpStream;

use support::{raw_request, request};

fn address(server: &LoopbackServer) -> SocketAddr {
    let port = server.page_url().port().expect("loopback port");
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

#[tokio::test]
async fn serves_the_isolated_page_and_bootstrap_with_security_headers() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let page_url = server.page_url();
    assert_eq!(page_url.scheme(), "http");
    assert_eq!(page_url.host_str(), Some("127.0.0.1"));
    let page_path = page_url.path().to_owned();
    let addr = address(&server);

    let page = request(addr, "GET", &page_path, "").await;
    assert_eq!(page.status, 200);
    assert_eq!(
        page.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(page.header("cache-control"), Some("no-store"));
    assert_eq!(page.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(page.header("x-content-type-options"), Some("nosniff"));
    let csp = page
        .header("content-security-policy")
        .expect("content security policy");
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains("script-src 'self' https://www.googletagmanager.com"));
    assert!(csp.contains(
        "connect-src 'self' https://www.google-analytics.com https://*.google-analytics.com https://*.analytics.google.com https://*.googletagmanager.com"
    ));
    let html = page.body_text();
    assert!(html.contains("./bootstrap.js"));
    assert!(!html.contains("<form"));
    assert!(!html.contains("__TAURI"));

    let bootstrap_path = format!("{page_path}bootstrap.js");
    let bootstrap = request(addr, "GET", &bootstrap_path, "").await;
    assert_eq!(bootstrap.status, 200);
    assert_eq!(
        bootstrap.header("content-type"),
        Some("application/javascript; charset=utf-8")
    );
    let script = bootstrap.body_text();
    assert!(script.contains("const measurementId = 'G-TEST1234';"));
    assert!(script.contains("const debugMode = false;"));
    assert!(script.contains("_ga=GA1.1.${cidFromUrl}"));
    assert!(script.contains("_ga_${measurementSuffix}=GS1.1."));
    assert!(script.contains("window[disableKey] = true;"));
    assert!(script.contains("window.gtag('set', tagConfig);"));
    assert!(script.contains("window.gtag('config', measurementId, tagConfig);"));
    assert!(script.contains("send_page_view: false"));
    assert!(script.contains("allow_google_signals: false"));
    assert!(script.contains("allow_ad_personalization_signals: false"));
    assert!(script.contains("ignore_referrer: true"));
    assert!(script.contains("page_location: 'http://127.0.0.1/analytics'"));
    assert!(script.contains(
        "https://www.googletagmanager.com/gtag/js?id=${encodeURIComponent(measurementId)}"
    ));
    assert!(script.contains("__DAILYPAPER_GA__"));
    assert!(!script.contains("__TAURI"));
    assert!(!script.contains("__DAILYPAPER_GA_MEASUREMENT_ID__"));
    assert!(!script.contains("__DAILYPAPER_GA_DEBUG_MODE__"));
    assert!(!script.contains("gtm.js?id="));
}

#[tokio::test]
async fn injects_debug_mode_when_configured() {
    let config = GaConfig::new("G-TEST1234")
        .expect("config")
        .with_debug_mode(true);
    let server = LoopbackServer::start(&config).await.expect("start server");
    let bootstrap_path = format!("{}bootstrap.js", server.page_url().path());
    let bootstrap = request(address(&server), "GET", &bootstrap_path, "").await;
    assert_eq!(bootstrap.status, 200);
    let script = bootstrap.body_text();
    assert!(script.contains("const debugMode = true;"));
    assert!(script.contains("if (debugMode === true) tagConfig.debug_mode = true;"));
}

#[tokio::test]
async fn builds_client_specific_page_urls() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let url = server
        .page_url_for_client("123456789.1700000000")
        .expect("client url");
    let params = url.query_pairs().collect::<Vec<_>>();
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].0, "cid");
    assert_eq!(params[0].1, "123456789.1700000000");
    assert!(server.page_url_for_client("invalid").is_err());
}

#[tokio::test]
async fn routes_status_and_ack_callbacks() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let mut server = LoopbackServer::start(&config).await.expect("start server");
    let addr = address(&server);
    let page_path = server.page_url().path().to_owned();
    let status_path = format!("{page_path}status");

    assert_eq!(
        request(addr, "POST", &status_path, "ready").await.status,
        204
    );
    assert_eq!(server.events_mut().recv().await, Some(ServerEvent::Ready));

    assert_eq!(
        request(addr, "POST", &status_path, "load_failed")
            .await
            .status,
        204
    );
    assert_eq!(
        server.events_mut().recv().await,
        Some(ServerEvent::LoadFailed)
    );

    let request_id = "0123456789abcdef0123456789abcdef";
    let ack_path = format!("{page_path}ack/{request_id}");
    assert_eq!(
        request(addr, "POST", &ack_path, "processed").await.status,
        204
    );
    assert_eq!(
        server.events_mut().recv().await,
        Some(ServerEvent::Acknowledged(request_id.to_owned()))
    );
}

#[tokio::test]
async fn rejects_unknown_routes_methods_and_invalid_callbacks() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let addr = address(&server);
    let page_path = server.page_url().path().to_owned();
    let status_path = format!("{page_path}status");
    let ack_path = format!("{page_path}ack/not-hex");

    let unknown = request(addr, "GET", "/unknown", "").await;
    assert_eq!(unknown.status, 404);

    let wrong_token_path = format!("/a/{}/", "0".repeat(64));
    assert_eq!(
        request(addr, "GET", &wrong_token_path, "").await.status,
        404
    );

    let wrong_method = request(addr, "GET", &status_path, "").await;
    assert_eq!(wrong_method.status, 405);
    assert_eq!(wrong_method.header("allow"), Some("POST"));

    assert_eq!(
        request(addr, "POST", &status_path, "unexpected")
            .await
            .status,
        400
    );
    assert_eq!(
        request(addr, "POST", &ack_path, "processed").await.status,
        400
    );
    let short_id_path = format!("{page_path}ack/abc");
    assert_eq!(
        request(addr, "POST", &short_id_path, "processed")
            .await
            .status,
        400
    );
    let valid_ack_path = format!("{page_path}ack/0123456789abcdef0123456789abcdef");
    assert_eq!(
        request(addr, "POST", &valid_ack_path, "wrong").await.status,
        400
    );
}

#[tokio::test]
async fn rejects_oversized_and_malformed_requests() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let addr = address(&server);
    let status_path = format!("{}status", server.page_url().path());

    let oversized = request(addr, "POST", &status_path, &"x".repeat(65)).await;
    assert_eq!(oversized.status, 413);

    let malformed = raw_request(addr, b"BROKEN\r\n\r\n").await;
    assert_eq!(malformed.status, 400);

    let transfer_encoding = raw_request(
        addr,
        b"POST /a/token/status HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    )
    .await;
    assert_eq!(transfer_encoding.status, 400);
}

#[tokio::test]
async fn applies_backpressure_to_callback_events() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let addr = address(&server);
    let status_path = format!("{}status", server.page_url().path());

    for _ in 0..16 {
        assert_eq!(
            request(addr, "POST", &status_path, "ready").await.status,
            204
        );
    }
    assert_eq!(
        request(addr, "POST", &status_path, "ready").await.status,
        429
    );
}

#[tokio::test]
async fn abort_releases_the_loopback_listener() {
    let config = GaConfig::new("G-TEST1234").expect("config");
    let server = LoopbackServer::start(&config).await.expect("start server");
    let addr = address(&server);
    server.abort();
    for _ in 0..100 {
        if server.is_finished() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(server.is_finished());
    assert!(TcpStream::connect(addr).await.is_err());
}
