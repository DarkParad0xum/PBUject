//! Download mit Prüfung der SHA-256 oder SHA-512, entspricht `download` und `_download_once`.

use crate::error::{PortableError, Result};
use crate::net;
use crate::spec::Release;
use flate2::read::MultiGzDecoder;
use frameject::i18n::{t, tf};
use sha2::{Digest, Sha256, Sha512};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

/// Fortschritt: (erreicht, gesamt). Gesamt ist 0, wenn unbekannt.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

const DOWNLOAD_CHUNK: usize = 256 * 1024;
/// Pro Lesevorgang, nicht für den ganzen Download (Virenscan der Firewall puffert).
const DOWNLOAD_TIMEOUT_MS: u32 = 60_000;

fn checksum_mismatch() -> &'static str {
    t(
        "Die Prüfsumme des Downloads stimmt nicht mit der Angabe der\nBezugsquelle überein. Die Datei wurde verworfen.",
        "The checksum of the download does not match the one given by\nthe download source. The file was discarded.",
    )
}

/// Kommt auch schon bei der Versionsprüfung, siehe `Source::fetch`.
pub fn no_checksum() -> &'static str {
    t("Die Bezugsquelle nennt keine Prüfsumme. Ohne sie wird nichts installiert.", "The download source gives no checksum. Nothing is installed without one.")
}

/// Wie Python: ein Prüfsummenfehler bricht sofort ab, alles andere probiert die nächste URL.
enum Fail {
    Checksum,
    Other(String),
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        Fail::Other(e.to_string())
    }
}

/// Zählt die Bytes, die über die Leitung kommen (vor dem Entpacken).
struct Counting<'a> {
    inner: &'a mut dyn Read,
    count: u64,
}

impl Read for Counting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count += n as u64;
        Ok(n)
    }
}

enum Source<'a> {
    Plain(Counting<'a>),
    Gzip(MultiGzDecoder<Counting<'a>>),
}

impl Source<'_> {
    fn received(&self) -> u64 {
        match self {
            Source::Plain(c) => c.count,
            Source::Gzip(d) => d.get_ref().count,
        }
    }

    /// Füllt `buf` so weit wie möglich, 0 heißt Ende.
    fn read_block(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0;
        while filled < buf.len() {
            let res = match self {
                Source::Plain(c) => c.read(&mut buf[filled..]),
                Source::Gzip(d) => d.read(&mut buf[filled..]),
            };
            match res {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(filled)
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 15) as usize] as char);
    }
    s
}

/// Die Länge der genannten Prüfsumme entscheidet über das Verfahren.
enum Hasher {
    Sha256(Sha256),
    Sha512(Sha512),
}

impl Hasher {
    fn for_sum(sum: &str) -> Hasher {
        if sum.len() == 128 { Hasher::Sha512(Sha512::new()) } else { Hasher::Sha256(Sha256::new()) }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Hasher::Sha256(h) => h.update(data),
            Hasher::Sha512(h) => h.update(data),
        }
    }

    fn finish(self) -> String {
        match self {
            Hasher::Sha256(h) => hex(&h.finalize()),
            Hasher::Sha512(h) => hex(&h.finalize()),
        }
    }
}

fn copy_inner(
    reader: &mut dyn Read,
    gzip: bool,
    declared: Option<u64>,
    release: &Release,
    check: bool,
    dest: &Path,
    on_progress: Progress,
) -> std::result::Result<(), Fail> {
    // Mit Content-Length zählt, was über die Leitung geht (Chrome). Ohne, weil gepackt
    // und ohne Länge ausgeliefert wird (Opera), zählt der entpackte Umfang gegen size.
    let (total, count_written) = match declared {
        Some(d) => (d, false),
        None => (release.size, true),
    };
    let mut file = File::create(dest)?;
    let counting = Counting { inner: reader, count: 0 };
    let mut source = if gzip {
        Source::Gzip(MultiGzDecoder::new(counting))
    } else {
        Source::Plain(counting)
    };
    let mut digest = Hasher::for_sum(&release.checksum);
    let mut buf = vec![0u8; DOWNLOAD_CHUNK];
    let mut written = 0u64;
    let mut reported = 0u64;
    on_progress(0, total);
    loop {
        let n = source.read_block(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        digest.update(&buf[..n]);
        written += n as u64;
        reported = if count_written { written } else { source.received() };
        on_progress(reported, total);
    }
    // Der Decoder liest das Ende des Datenstroms erst nach dem letzten Block.
    let last = if count_written { written } else { source.received() };
    if last != reported {
        on_progress(last, total);
    }
    file.flush()?;
    drop(file);

    if check && digest.finish() != release.checksum.to_ascii_lowercase() {
        let _ = std::fs::remove_file(dest);
        return Err(Fail::Checksum);
    }
    Ok(())
}

/// Schreibt den Inhalt von `reader` nach `dest`, entpackt bei `gzip` und prüft die Summe.
pub fn copy_verified(
    reader: &mut dyn Read,
    gzip: bool,
    declared: Option<u64>,
    release: &Release,
    dest: &Path,
    on_progress: Progress,
) -> Result<()> {
    copy_inner(reader, gzip, declared, release, true, dest, on_progress).map_err(|f| match f {
        Fail::Checksum => PortableError(checksum_mismatch().into()),
        Fail::Other(msg) => PortableError(msg),
    })
}

fn download_once(url: &str, release: &Release, check: bool, dest: &Path, on_progress: Progress) -> std::result::Result<(), Fail> {
    // Manche Server liefern unkomprimierte Installer auf Wunsch gepackt aus.
    // Bei Chrome halbiert das die Übertragung.
    let req = net::Request {
        user_agent: net::USER_AGENT,
        headers: &[("Accept-Encoding", "gzip")],
        timeout_ms: DOWNLOAD_TIMEOUT_MS,
    };
    let mut resp = net::get(url, &req).map_err(|e| Fail::Other(e.0))?;
    let gzip = resp
        .content_encoding
        .as_deref()
        .is_some_and(|e| e.eq_ignore_ascii_case("gzip"));
    let declared = resp.content_length;
    copy_inner(&mut resp, gzip, declared, release, check, dest, on_progress)
}

/// Lädt eine Datei und prüft die gemeldete Prüfsumme. URLs der Reihe nach.
pub fn download(release: &Release, dest: &Path, on_progress: Progress) -> Result<()> {
    if release.checksum.is_empty() {
        return Err(PortableError(no_checksum().into()));
    }
    from_urls(release, true, dest, on_progress)
}

/// Für Quellen ohne Prüfsumme. Der Aufrufer muss danach die Signaturen prüfen, siehe `AppSpec::signer`.
pub fn download_unchecked(release: &Release, dest: &Path, on_progress: Progress) -> Result<()> {
    from_urls(release, !release.checksum.is_empty(), dest, on_progress)?;
    complete(release, dest)
}

/// Wenigstens die Größe muss stimmen, Datendateien sind nicht signiert.
fn complete(release: &Release, dest: &Path) -> Result<()> {
    let size = std::fs::metadata(dest)?.len();
    if size != release.size {
        let _ = std::fs::remove_file(dest);
        return Err(PortableError(tf(
            "Der Download ist unvollständig oder wurde inzwischen ersetzt ({} statt {} Bytes).\nBitte neu prüfen.",
            "The download is incomplete or has been replaced in the meantime ({} instead of {} bytes).\nPlease check again.",
            &[&size.to_string(), &release.size.to_string()],
        )));
    }
    Ok(())
}

fn from_urls(release: &Release, check: bool, dest: &Path, on_progress: Progress) -> Result<()> {
    let mut errors = Vec::new();
    for url in &release.urls {
        match download_once(url, release, check, dest, on_progress) {
            Ok(()) => return Ok(()),
            Err(Fail::Checksum) => return Err(PortableError(checksum_mismatch().into())),
            Err(Fail::Other(msg)) => errors.push(format!("{url}\n  {msg}")),
        }
    }
    Err(PortableError(tf("Der Download ist fehlgeschlagen:\n\n{}", "The download failed:\n\n{}", &[&errors.join("\n")])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use sha2::{Digest, Sha256};
    use std::io::{Cursor, Write};

    /// 1 MiB Muster, das sich nicht in jeder Blockgröße wiederholt.
    fn pattern() -> Vec<u8> {
        (0..1024 * 1024u32).map(|i| (i % 251) as u8 ^ (i >> 12) as u8).collect()
    }

    fn sha_hex(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn release(data: &[u8], checksum: String) -> Release {
        Release {
            build: "1".into(),
            display: "1".into(),
            filename: "setup.exe".into(),
            size: data.len() as u64,
            checksum,
            urls: vec![],
            lang: None,
        }
    }

    /// Führt `copy_verified` aus und liefert Ergebnis und alle Fortschrittsmeldungen.
    fn run(
        input: &[u8],
        gzip: bool,
        declared: Option<u64>,
        rel: &Release,
        dest: &Path,
    ) -> (Result<()>, Vec<(u64, u64)>) {
        let mut calls = Vec::new();
        let mut cb = |a: u64, b: u64| calls.push((a, b));
        let res = copy_verified(&mut Cursor::new(input), gzip, declared, rel, dest, &mut cb);
        (res, calls)
    }

    #[test]
    fn plain_with_length_reports_received() {
        let data = pattern();
        let dest = testdir("download_plain").join("setup.exe");
        let len = data.len() as u64;
        let (res, calls) = run(&data, false, Some(len), &release(&data, sha_hex(&data)), &dest);
        assert_eq!(res, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(calls.first(), Some(&(0, len)));
        assert_eq!(calls.last(), Some(&(len, len)));
    }

    #[test]
    fn sha512_counts_as_well() {
        let data = pattern();
        let dest = testdir("download_sha512").join("setup.exe");
        let sum: String = sha2::Sha512::digest(&data).iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(run(&data, false, None, &release(&data, sum.clone()), &dest).0, Ok(()));
        let wrong = format!("{}0", &sum[..127]);
        for bad in [if wrong == sum { format!("{}1", &sum[..127]) } else { wrong }, sum[..64].to_string()] {
            assert!(run(&data, false, None, &release(&data, bad), &dest).0.is_err());
            assert!(!dest.exists());
        }
    }

    #[test]
    fn gzip_without_length_reports_written_against_size() {
        let data = pattern();
        let packed = gzip(&data);
        let dest = testdir("download_gzip_nolen").join("setup.exe");
        let len = data.len() as u64;
        let (res, calls) = run(&packed, true, None, &release(&data, sha_hex(&data)), &dest);
        assert_eq!(res, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(calls.last(), Some(&(len, len)));
    }

    #[test]
    fn gzip_with_length_reports_received_bytes() {
        let data = pattern();
        let packed = gzip(&data);
        let dest = testdir("download_gzip_len").join("setup.exe");
        let plen = packed.len() as u64;
        let (res, calls) = run(&packed, true, Some(plen), &release(&data, sha_hex(&data)), &dest);
        assert_eq!(res, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(calls.last(), Some(&(plen, plen)));
    }

    #[test]
    fn sha_case_insensitive_and_mismatch_deletes() {
        let data = pattern();
        let dir = testdir("download_sha");
        let dest = dir.join("setup.exe");

        let upper = release(&data, sha_hex(&data).to_ascii_uppercase());
        assert_eq!(run(&data, false, None, &upper, &dest).0, Ok(()));

        let wrong = release(&data, sha_hex(b"anders"));
        let err = run(&data, false, None, &wrong, &dest).0.unwrap_err();
        assert!(err.0.starts_with("Die Prüfsumme des Downloads stimmt nicht"), "{}", err.0);
        assert!(!dest.exists());

        // Ohne Prüfsumme bleibt nichts liegen, was installiert werden könnte
        let empty = release(&data, String::new());
        assert!(run(&data, false, None, &empty, &dest).0.is_err());
        assert!(!dest.exists());
        assert_eq!(download(&empty, &dest, &mut |_, _| {}).unwrap_err().0, no_checksum());
    }

    #[test]
    fn ohne_pruefsumme_zaehlt_die_groesse() {
        let dest = testdir("download_size").join("setup.exe");
        std::fs::write(&dest, b"12345").unwrap();
        assert_eq!(complete(&release(b"abcde", String::new()), &dest), Ok(()));
        assert!(complete(&release(b"abcdef", String::new()), &dest).unwrap_err().0.contains("5 statt 6 Bytes"));
        assert!(!dest.exists());
    }

    #[test]
    #[ignore]
    fn live_download_collects_http_errors() {
        let dest = testdir("download_live_404").join("x.bin");
        let mut rel = release(b"", "0".repeat(64));
        rel.urls = vec![
            "https://github.com/ungoogled-software/gibt-es-nicht-404".into(),
            "https://unerreichbar.invalid/x".into(),
        ];
        let err = download(&rel, &dest, &mut |_, _| {}).unwrap_err();
        println!("{}", err.0);
        assert!(err.0.starts_with("Der Download ist fehlgeschlagen:\n\nhttps://github.com/"));
        assert!(err.0.contains("\n  HTTP 404"), "{}", err.0);
    }
}
