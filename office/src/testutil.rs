//! Gemeinsame Testhilfen. Nur für Tests übersetzt.

use std::path::PathBuf;

/// Frischer, leerer Testordner unter `target\tests`. `OFFICE_TESTDIR` überschreibt die Basis.
pub(crate) fn testdir(name: &str) -> PathBuf {
    let base = match std::env::var("OFFICE_TESTDIR") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join(r"target\tests\office"),
    };
    let dir = base.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Kleiner Server: Pfad zu Inhalt, alles andere 404.
pub(crate) fn site(pages: &'static [(&'static str, &'static str)]) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let (mut s, mut b) = (s.unwrap(), [0u8; 4096]);
            let n = s.read(&mut b).unwrap_or(0);
            let head = String::from_utf8_lossy(&b[..n]).to_string();
            let path = head.split(' ').nth(1).unwrap_or("").to_string();
            let hit = pages.iter().find(|(p, _)| *p == path);
            let (status, body) = hit.map_or(("404 Not Found", ""), |(_, b)| ("200 OK", b));
            let body = if head.starts_with("HEAD") { "" } else { body };
            let len = hit.map_or(0, |(_, b)| b.len());
            let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}");
        }
    });
    base
}
