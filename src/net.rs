//! HTTP über WinHTTP, entspricht `read_json_url`, `post_xml` und dem Netzteil von `_download_once`.
//!
//! Proxy und PAC kommen aus den Windows-Einstellungen, die Zertifikate prüft Windows
//! (eine HTTPS-Prüfung der Firewall mit eigener CA im Windows-Speicher funktioniert damit).
//! gzip entpackt nicht WinHTTP, sondern der Aufrufer, damit Fortschritt und Prüfsumme stimmen.

use crate::error::{PortableError, Result};
use crate::sys::wide;
use frameject::i18n::{t, tf};
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::Diagnostics::Debug::{
    FormatMessageW, FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

pub const USER_AGENT: &str = "portable-app-updater";
const QUERY_TIMEOUT_MS: u32 = 30_000;

/// Einstellungen je Aufruf.
pub struct Request<'a> {
    pub user_agent: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    /// Gilt für Namensauflösung, Verbindung, Senden und jeden einzelnen Lesevorgang.
    pub timeout_ms: u32,
}

/// Ein WinHTTP-Handle, das beim Verlassen geschlossen wird.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle stammt von WinHTTP und wird genau einmal geschlossen.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// Antwort mit offenem Datenstrom. Die Felder werden in Deklarationsreihenfolge
/// freigegeben: erst die Anfrage, dann die Verbindung, zuletzt die Sitzung.
pub struct Response {
    pub status: u16,
    /// Adresse nach allen Weiterleitungen.
    pub final_url: String,
    pub content_length: Option<u64>,
    pub content_encoding: Option<String>,
    pub last_modified: Option<String>,
    request: Handle,
    _connect: Handle,
    _session: Handle,
}

impl io::Read for Response {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        let mut n = 0u32;
        // SAFETY: buf ist mindestens len Bytes groß, n ein gültiger Ausgabezeiger.
        let ok = unsafe { WinHttpReadData(self.request.0, buf.as_mut_ptr().cast(), len, &mut n) };
        if ok == 0 {
            return Err(io::Error::other(last_error().0));
        }
        Ok(n as usize)
    }
}

/// Lesbarer Text zu einem Win32- oder WinHTTP-Fehlercode.
fn error_text(code: u32) -> String {
    let mut buf = [0u16; 512];
    let module_name = wide("winhttp.dll");
    // SAFETY: Puffer und Länge passen zusammen, Einfügungen sind abgeschaltet,
    // das Modul ist geladen, solange WinHTTP benutzt wird (sonst null, dann nur System).
    let n = unsafe {
        let module = GetModuleHandleW(module_name.as_ptr());
        FormatMessageW(
            FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
            module as *const c_void,
            code,
            0,
            buf.as_mut_ptr(),
            buf.len() as u32,
            null(),
        )
    };
    let text = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]);
    let text = text.trim();
    if text.is_empty() {
        tf("Fehler {}", "Error {}", &[&code.to_string()])
    } else {
        tf("{} (Fehler {})", "{} (error {})", &[text, &code.to_string()])
    }
}

fn last_error() -> PortableError {
    // SAFETY: keine Vorbedingungen.
    PortableError(error_text(unsafe { GetLastError() }))
}

/// Prüft das Ergebnis eines WinHTTP-Aufrufs, der BOOL liefert.
fn check(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn open_handle(h: *mut c_void) -> Result<Handle> {
    if h.is_null() {
        Err(last_error())
    } else {
        Ok(Handle(h))
    }
}

/// Liest einen Kopf als Text, `None`, wenn er fehlt.
fn query_header(request: &Handle, level: u32) -> Result<Option<String>> {
    let mut bytes = 0u32;
    // SAFETY: erster Aufruf ohne Puffer fragt nur die Länge in Bytes ab.
    let ok = unsafe { WinHttpQueryHeaders(request.0, level, null(), null_mut(), &mut bytes, null_mut()) };
    if ok == 0 {
        // SAFETY: keine Vorbedingungen.
        match unsafe { GetLastError() } {
            ERROR_WINHTTP_HEADER_NOT_FOUND => return Ok(None),
            ERROR_INSUFFICIENT_BUFFER => {}
            _ => return Err(last_error()),
        }
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: Puffer hat die angegebene Größe in Bytes.
    check(unsafe { WinHttpQueryHeaders(request.0, level, null(), buf.as_mut_ptr().cast(), &mut bytes, null_mut()) })?;
    Ok(Some(String::from_utf16_lossy(&buf[..(bytes as usize / 2).min(buf.len())])))
}

/// Adresse nach den Weiterleitungen.
fn query_url(request: &Handle) -> Result<String> {
    let mut bytes = 0u32;
    // SAFETY: erster Aufruf ohne Puffer fragt nur die Länge in Bytes ab.
    let ok = unsafe { WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, null_mut(), &mut bytes) };
    // SAFETY: keine Vorbedingungen.
    if ok == 0 && unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
        return Err(last_error());
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: Puffer hat die angegebene Größe in Bytes.
    check(unsafe { WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, buf.as_mut_ptr().cast(), &mut bytes) })?;
    let chars = (bytes as usize / 2).min(buf.len());
    let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
    Ok(String::from_utf16_lossy(&buf[..end]))
}

/// Teile einer Adresse, wie WinHTTP sie braucht.
struct Target {
    host: Vec<u16>,
    port: u16,
    /// Pfad samt Query, nullterminiert.
    path: Vec<u16>,
    secure: bool,
}

fn crack(url: &str) -> Result<Target> {
    let invalid = || PortableError(tf("Ungültige Adresse: {}", "Invalid address: {}", &[url]));
    let wurl: Vec<u16> = url.encode_utf16().collect();
    // SAFETY: URL_COMPONENTS ist eine reine C-Struktur, Nullen sind ein gültiger Anfang.
    let mut uc: URL_COMPONENTS = unsafe { std::mem::zeroed() };
    uc.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
    // Länge ungleich 0 heißt: Zeiger in die übergebene Adresse liefern.
    uc.dwSchemeLength = u32::MAX;
    uc.dwHostNameLength = u32::MAX;
    uc.dwUrlPathLength = u32::MAX;
    uc.dwExtraInfoLength = u32::MAX;
    let len = u32::try_from(wurl.len()).map_err(|_| invalid())?;
    // SAFETY: wurl lebt bis zum Ende der Funktion, die Zeiger in uc zeigen hinein.
    if unsafe { WinHttpCrackUrl(wurl.as_ptr(), len, 0, &mut uc) } == 0 {
        return Err(invalid());
    }
    let part = |ptr: *mut u16, len: u32| -> &[u16] {
        if ptr.is_null() || len == 0 {
            &[]
        } else {
            // SAFETY: WinHTTP liefert Zeiger samt Länge innerhalb von wurl.
            unsafe { std::slice::from_raw_parts(ptr, len as usize) }
        }
    };
    let secure = match uc.nScheme {
        WINHTTP_INTERNET_SCHEME_HTTPS => true,
        WINHTTP_INTERNET_SCHEME_HTTP => false,
        _ => return Err(invalid()),
    };
    let host = part(uc.lpszHostName, uc.dwHostNameLength);
    if host.is_empty() {
        return Err(invalid());
    }
    let mut path: Vec<u16> = part(uc.lpszUrlPath, uc.dwUrlPathLength).to_vec();
    if path.is_empty() {
        path.push(b'/' as u16);
    }
    path.extend_from_slice(part(uc.lpszExtraInfo, uc.dwExtraInfoLength));
    path.push(0);
    Ok(Target {
        host: host.iter().copied().chain(std::iter::once(0)).collect(),
        port: uc.nPort,
        path,
        secure,
    })
}

fn send(url: &str, verb: &str, body: &[u8], extra: &[(&str, &str)], req: &Request) -> Result<Response> {
    let target = crack(url)?;
    let agent = wide(req.user_agent);
    let wait = req.timeout_ms.min(i32::MAX as u32) as i32;
    // SAFETY: alle Zeichenketten sind nullterminiert und leben über die Aufrufe hinaus.
    let session = open_handle(unsafe {
        WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0)
    })?;
    // SAFETY: gültiges Sitzungs-Handle.
    check(unsafe { WinHttpSetTimeouts(session.0, wait, wait, wait, wait) })?;
    // SAFETY: gültiges Sitzungs-Handle, Host nullterminiert.
    let connect = open_handle(unsafe { WinHttpConnect(session.0, target.host.as_ptr(), target.port, 0) })?;
    let verb = wide(verb);
    let flags = if target.secure { WINHTTP_FLAG_SECURE } else { 0 };
    // SAFETY: gültiges Verbindungs-Handle, Zeichenketten nullterminiert, null heißt Standard.
    let request = open_handle(unsafe {
        WinHttpOpenRequest(connect.0, verb.as_ptr(), target.path.as_ptr(), null(), null(), null(), flags)
    })?;

    let mut headers = String::new();
    for (name, value) in req.headers.iter().chain(extra) {
        headers.push_str(name);
        headers.push_str(": ");
        headers.push_str(value);
        headers.push_str("\r\n");
    }
    let headers: Vec<u16> = headers.encode_utf16().collect();
    let body_len = u32::try_from(body.len()).map_err(|_| PortableError(t("Anfrage zu groß", "Request too large").into()))?;
    let header_len = u32::try_from(headers.len()).map_err(|_| PortableError(t("Anfrage zu groß", "Request too large").into()))?;
    let header_ptr = if headers.is_empty() { null() } else { headers.as_ptr() };
    let body_ptr: *const c_void = if body.is_empty() { null() } else { body.as_ptr().cast() };
    // SAFETY: Kopfzeilen und Rumpf leben bis nach dem Aufruf, Längen passen dazu.
    check(unsafe { WinHttpSendRequest(request.0, header_ptr, header_len, body_ptr, body_len, body_len, 0) })?;
    // SAFETY: gültiges Anfrage-Handle, reserviert muss null sein.
    check(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;

    let status_text = query_header(&request, WINHTTP_QUERY_STATUS_CODE)?.unwrap_or_default();
    let status: u16 = match status_text.trim().parse() {
        Ok(s) if s > 0 => s,
        _ => return Err(PortableError(tf("Ungültige Antwort des Servers (Status \"{}\")", "Invalid response from the server (status \"{}\")", &[status_text.trim()]))),
    };
    let content_length = query_header(&request, WINHTTP_QUERY_CONTENT_LENGTH)?.and_then(|s| s.trim().parse().ok());
    let content_encoding = query_header(&request, WINHTTP_QUERY_CONTENT_ENCODING)?.map(|s| s.trim().to_string());
    let last_modified = query_header(&request, WINHTTP_QUERY_LAST_MODIFIED)?.map(|s| s.trim().to_string());
    let final_url = query_url(&request)?;
    let resp = Response {
        status,
        final_url,
        content_length,
        content_encoding,
        last_modified,
        request,
        _connect: connect,
        _session: session,
    };
    if status >= 400 {
        let reason = query_header(&resp.request, WINHTTP_QUERY_STATUS_TEXT).ok().flatten().unwrap_or_default();
        return Err(PortableError(format!("HTTP {status} {}", reason.trim()).trim_end().to_string()));
    }
    Ok(resp)
}

/// GET-Anfrage. Status ab 400 wird zum Fehler "HTTP <code> <Text>".
pub fn get(url: &str, req: &Request) -> Result<Response> {
    send(url, "GET", &[], &[], req)
}

/// HEAD-Anfrage: nur Kopfzeilen, kein Rumpf. Status ab 400 wird zum Fehler.
pub fn head(url: &str, req: &Request) -> Result<Response> {
    send(url, "HEAD", &[], &[], req)
}

/// POST-Anfrage mit Rumpf. Status ab 400 wird zum Fehler "HTTP <code> <Text>".
pub fn post(url: &str, body: &[u8], content_type: &str, req: &Request) -> Result<Response> {
    send(url, "POST", body, &[("Content-Type", content_type)], req)
}

/// Liest die ganze Antwort.
pub fn read_all(mut resp: Response) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    io::Read::read_to_end(&mut resp, &mut out)?;
    Ok(out)
}

/// Statuscode aus einem Fehler von `get`/`post`, falls es ein HTTP-Fehler war.
pub fn http_status(err: &PortableError) -> Option<u16> {
    let rest = err.0.strip_prefix("HTTP ")?;
    let digits = rest.split(' ').next()?;
    digits.parse().ok()
}

/// Holt eine JSON-Antwort, etwa von der GitHub-Releases-Schnittstelle.
pub fn read_json_url(url: &str) -> Result<serde_json::Value> {
    let req = Request {
        user_agent: USER_AGENT,
        headers: &[("Accept", "application/vnd.github+json")],
        timeout_ms: QUERY_TIMEOUT_MS,
    };
    let fail = |msg: &str| PortableError(tf("Die Versionsliste ist nicht erreichbar:\n{}", "The version list cannot be reached:\n{}", &[msg]));
    let resp = get(url, &req).map_err(|e| match http_status(&e) {
        Some(403 | 429) => PortableError(
            t(
                "Die Bezugsquelle hat die Anfrage abgelehnt, möglicherweise ist\ndas Limit für unangemeldete Zugriffe erreicht.\nBitte später erneut versuchen.",
                "The download source refused the request, possibly because\nthe limit for anonymous access has been reached.\nPlease try again later.",
            )
            .into(),
        ),
        _ => fail(&e.0),
    })?;
    let body = read_all(resp).map_err(|e| fail(&e.0))?;
    serde_json::from_slice(&body).map_err(|e| fail(&e.to_string()))
}

/// Sendet eine XML-Anfrage, wie sie die Omaha-Updateserver erwarten.
pub fn post_xml(url: &str, body: &str, user_agent: &str) -> Result<Vec<u8>> {
    let req = Request { user_agent, headers: &[], timeout_ms: QUERY_TIMEOUT_MS };
    post(url, body.as_bytes(), "application/x-www-form-urlencoded", &req)
        .and_then(read_all)
        .map_err(|e| PortableError(tf("Der Updateserver ist nicht erreichbar:\n{}", "The update server cannot be reached:\n{}", &[&e.0])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_status_nur_bei_http_fehlern() {
        assert_eq!(http_status(&PortableError("HTTP 403 Forbidden".into())), Some(403));
        assert_eq!(http_status(&PortableError("HTTP 429".into())), Some(429));
        assert_eq!(http_status(&PortableError("Zeitlimit (Fehler 12002)".into())), None);
    }

    #[test]
    fn crack_trennt_host_port_und_pfad() {
        let t = crack("https://example.org/a/b?x=1&y=2").unwrap();
        assert!(t.secure);
        assert_eq!(t.port, 443);
        assert_eq!(String::from_utf16_lossy(&t.host), "example.org\0");
        assert_eq!(String::from_utf16_lossy(&t.path), "/a/b?x=1&y=2\0");

        let t = crack("http://example.org:8080").unwrap();
        assert!(!t.secure);
        assert_eq!(t.port, 8080);
        assert_eq!(String::from_utf16_lossy(&t.path), "/\0");

        assert!(crack("ftp://example.org/x").is_err());
        assert!(crack("kein url").is_err());
    }

    #[test]
    fn fehlertext_nennt_den_code() {
        let text = error_text(ERROR_WINHTTP_TIMEOUT);
        assert!(text.ends_with("(Fehler 12002)"), "{text}");
        assert!(text.len() > "(Fehler 12002)".len(), "kein lesbarer Text: {text}");
    }

    #[test]
    #[ignore]
    fn live_unerreichbarer_host() {
        let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: 5_000 };
        let err = get("https://unerreichbar.invalid/", &req).err().unwrap();
        assert!(!err.0.is_empty());
        let err = post_xml("https://unerreichbar.invalid/", "<x/>", USER_AGENT).unwrap_err();
        assert!(err.0.starts_with("Der Updateserver ist nicht erreichbar:\n"), "{}", err.0);
    }

    #[test]
    #[ignore]
    fn live_github_json_and_redirect() {
        let v = read_json_url("https://api.github.com/repos/ungoogled-software/ungoogled-chromium-windows/releases/latest")
            .unwrap();
        assert!(v.get("tag_name").and_then(|t| t.as_str()).is_some(), "{v}");

        let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: QUERY_TIMEOUT_MS };
        let resp = get("https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=de", &req).unwrap();
        println!("final_url = {}", resp.final_url);
        assert!(resp.final_url.contains("/releases/"), "{}", resp.final_url);
    }
}
