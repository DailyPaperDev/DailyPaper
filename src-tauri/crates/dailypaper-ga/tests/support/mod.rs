#![allow(dead_code)]

use std::net::SocketAddr;

use dailypaper_storage::Storage;
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub struct TestStorage {
    pub storage: Storage,
    _dir: TempDir,
}

pub async fn test_storage() -> TestStorage {
    let dir = tempfile::tempdir().expect("temp dir");
    let database = dir.path().join("radar.db");
    let storage = Storage::open_with_data_dir(&database, dir.path())
        .await
        .expect("open storage");
    TestStorage { storage, _dir: dir }
}

pub struct RawResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl RawResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub async fn raw_request(addr: SocketAddr, bytes: &[u8]) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.expect("connect loopback");
    stream.write_all(bytes).await.expect("write request");
    stream.shutdown().await.expect("shutdown write side");
    let mut data = Vec::new();
    stream.read_to_end(&mut data).await.expect("read response");

    let delimiter = data
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("response header delimiter");
    let head = std::str::from_utf8(&data[..delimiter]).expect("utf8 response head");
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .expect("status line")
        .split_ascii_whitespace()
        .nth(1)
        .expect("status code")
        .parse::<u16>()
        .expect("numeric status");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        })
        .collect();
    RawResponse {
        status,
        headers,
        body: data[delimiter + 4..].to_vec(),
    }
}

pub async fn request(addr: SocketAddr, method: &str, target: &str, body: &str) -> RawResponse {
    let bytes = format!(
        "{method} {target} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    raw_request(addr, bytes.as_bytes()).await
}
