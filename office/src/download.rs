//! Download mit SHA-256-Prüfung.

use crate::error::{PortableError, Result};
use crate::net;
use frameject::i18n::{t, tf};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

/// Fortschritt: (erreicht, gesamt). Gesamt ist 0, wenn unbekannt.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

const CHUNK: usize = 256 * 1024;
/// Pro Lesevorgang, nicht für den ganzen Download (Virenscan der Firewall puffert).
const TIMEOUT_MS: u32 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

fn checksum_mismatch() -> &'static str {
    t(
        "Die Prüfsumme des Downloads stimmt nicht mit der Angabe der\nBezugsquelle überein. Die Datei wurde verworfen.",
        "The checksum of the download does not match the one given by\nthe download source. The file was discarded.",
    )
}

pub fn no_checksum() -> &'static str {
    t("Die Bezugsquelle nennt keine Prüfsumme. Ohne sie wird nichts installiert.", "The download source gives no checksum. Nothing is installed without one.")
}

/// Lädt eine Datei und prüft ihre SHA-256. Nach einem Fehler bleibt nichts liegen.
pub fn download(file: &RemoteFile, dest: &Path, on_progress: Progress) -> Result<()> {
    if file.sha256.is_empty() {
        return Err(PortableError(no_checksum().into()));
    }
    let fail = |e: PortableError| PortableError(tf("Der Download ist fehlgeschlagen:\n\n{}", "The download failed:\n\n{}", &[&format!("{}\n  {}", file.url, e.0)]));
    let req = net::Request { user_agent: net::USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let mut resp = net::get(&file.url, &req).map_err(fail)?;
    let total = resp.content_length.unwrap_or(file.size);
    let sum = copy(&mut resp, total, dest, on_progress).map_err(|e| {
        let _ = std::fs::remove_file(dest);
        fail(e.into())
    })?;
    check(&sum, file, dest)
}

fn copy(reader: &mut dyn Read, total: u64, dest: &Path, on_progress: Progress) -> io::Result<String> {
    let mut out = File::create(dest)?;
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    on_progress(0, total);
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        out.write_all(&buf[..n])?;
        digest.update(&buf[..n]);
        done += n as u64;
        on_progress(done, total);
    }
    out.flush()?;
    Ok(digest.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Stimmt die Prüfsumme einer Datei, die schon hier liegt?
pub fn fits(path: &Path, file: &RemoteFile) -> bool {
    let sum = || -> io::Result<String> {
        let (mut f, mut digest, mut buf) = (File::open(path)?, Sha256::new(), vec![0u8; CHUNK]);
        loop {
            match f.read(&mut buf)? {
                0 => return Ok(digest.finalize().iter().map(|b| format!("{b:02x}")).collect()),
                n => digest.update(&buf[..n]),
            }
        }
    };
    !file.sha256.is_empty() && sum().is_ok_and(|s| s.eq_ignore_ascii_case(&file.sha256))
}

fn check(sum: &str, file: &RemoteFile, dest: &Path) -> Result<()> {
    if sum.eq_ignore_ascii_case(&file.sha256) {
        return Ok(());
    }
    let _ = std::fs::remove_file(dest);
    Err(PortableError(checksum_mismatch().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    fn pattern() -> Vec<u8> {
        (0..1024 * 1024u32).map(|i| (i % 251) as u8 ^ (i >> 12) as u8).collect()
    }

    fn sha(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Ein Server für genau eine Antwort.
    fn serve(body: Vec<u8>, claimed: usize) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x.msi", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0u8; 4096]);
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {claimed}\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&body);
        });
        url
    }

    #[test]
    fn ohne_pruefsumme_wird_nichts_geladen() {
        let f = RemoteFile { url: "http://127.0.0.1:9/x".into(), size: 1, sha256: String::new() };
        let e = download(&f, &testdir("dl_ohne").join("x"), &mut |_, _| {}).unwrap_err();
        assert_eq!(e.0, no_checksum());
    }

    #[test]
    fn laedt_und_meldet_fortschritt() {
        let data = pattern();
        let dest = testdir("dl_gut").join("x.msi");
        let f = RemoteFile { url: serve(data.clone(), data.len()), size: 0, sha256: sha(&data).to_uppercase() };
        let mut calls = Vec::new();
        download(&f, &dest, &mut |a, b| calls.push((a, b))).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let all = data.len() as u64;
        assert_eq!((calls[0], calls[calls.len() - 1]), ((0, all), (all, all)));
    }

    #[test]
    fn falsche_summe_und_abbruch_lassen_nichts_liegen() {
        let data = pattern();
        let dest = testdir("dl_schlecht").join("x.msi");
        let f = RemoteFile { url: serve(data.clone(), data.len()), size: 0, sha256: sha(b"anders") };
        assert_eq!(download(&f, &dest, &mut |_, _| {}).unwrap_err().0, checksum_mismatch());
        assert!(!dest.exists());
        // Die Verbindung endet nach der Hälfte
        let f = RemoteFile { url: serve(data[..500_000].to_vec(), data.len()), size: 0, sha256: sha(&data) };
        assert!(download(&f, &dest, &mut |_, _| {}).is_err());
        assert!(!dest.exists());
    }
}
