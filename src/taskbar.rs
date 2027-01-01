//! Unter welcher Kennung (AppUserModelID) ein Browser seine Fenster in der Taskleiste führt. Steht dieselbe in der Verknüpfung des
//! Starters, sind angeheftetes Symbol und laufendes Fenster eins. Gemessen am 31.12.2026, siehe `docs/kanaele.md`. Ändert ein
//! Hersteller das, gibt es wieder zwei Symbole, mehr passiert nicht.

use crate::spec::{AppSpec, ProfileStyle};
use md5::{Digest, Md5};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

/// So lang darf eine Kennung bei Chromium werden
const CHROMIUM_MAX: usize = 64;

/// Name, mit dem sich ein Browser auf Chromium-Basis meldet. Fehlen Chromium, Ungoogled Chromium und Iron: alle drei heißen
/// `Chromium` und fielen in der Taskleiste zusammen. Opera setzt keine, dann gilt der Pfad der exe, und mit
/// dem heftet Windows nichts an. Kanäle heißen wie
/// die Hauptzeile, sie unterscheidet der Ordner des Profils.
fn chromium_name(folder: &str) -> Option<&'static str> {
    Some(match folder {
        "Brave" => "Brave",
        "Chrome" => "Chrome",
        "Edge" => "MSEdgeInternal",
        "Vivaldi" => "Vivaldi",
        _ => return None,
    })
}

/// Für die Verknüpfung des Starters. Was sich nicht nachrechnen lässt, bekommt eine eigene.
pub fn app_id(spec: &AppSpec, root: &Path) -> String {
    let theirs = match spec.profile_style {
        ProfileStyle::Mozilla => Some(mozilla_id(&spec.install_dir(root))),
        ProfileStyle::Chromium => chromium_name(spec.folder_name).and_then(|name| chromium_id(name, &user_sid()?, &crate::folders::load(spec, root).profile)),
    };
    theirs.unwrap_or_else(|| format!("Portaject.{}", spec.key))
}

/// Name und Benutzer, dahinter der Ordner des Profils. Jeder Teil wird in der Mitte gekürzt, bis alles hineinpasst. Ohne eigenes
/// Profil wäre es die Kennung des installierten Browsers, die bekommt Portaject nicht.
fn chromium_id(name: &str, sid: &str, profile: &str) -> Option<String> {
    let user = format!("{name}.{}", base32(&Md5::digest(sid)));
    let folder = Path::new(profile).file_name()?.to_string_lossy().replace(' ', "");
    let parts = [user, format!("{folder}.Default")];
    let max = (CHROMIUM_MAX - 1) / parts.len();
    let short = |p: &String| {
        let c: Vec<char> = p.chars().collect();
        if c.len() <= max { p.clone() } else { c[..max / 2].iter().chain(&c[c.len() - (max - max / 2)..]).collect() }
    };
    Some(parts.each_ref().map(short).join("."))
}

fn base32(data: &[u8]) -> String {
    let (mut out, mut bits, mut n) = (String::new(), 0u32, 0);
    let mut push = |v: u32| out.push(char::from(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(v & 31) as usize]));
    for b in data {
        bits = bits << 8 | u32::from(*b);
        n += 8;
        while n >= 5 {
            n -= 5;
            push(bits >> n);
        }
    }
    if n > 0 {
        push(bits << (5 - n));
    }
    out
}

/// Kennung des angemeldeten Benutzers, `S-1-5-21-...`.
fn user_sid() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: Der Puffer ist für `TOKEN_USER` ausgerichtet und groß genug für jede SID. Der Text wird kopiert und freigegeben.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let (mut buf, mut len) = ([0u64; 32], 0);
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut len);
        CloseHandle(token);
        let mut text = std::ptr::null_mut();
        if ok == 0 || ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text) == 0 {
            return None;
        }
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Some(sid)
    }
}

/// Firefox und alles daraus: die Prüfsumme des Programmordners.
pub fn mozilla_id(dir: &Path) -> String {
    let bytes: Vec<u8> = dir.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
    format!("{:X}", city::hash64(&bytes))
}

/// CityHash64 in Version 1, wie Mozilla es mitbringt. Copyright (c) 2011 Google, Inc., MIT-Lizenz, von Geoff Pike und Jyrki
/// Alakuijala, hier nach Rust übertragen. Der Lizenztext steht in `assets/LIZENZEN.txt`.
mod city {
    const K0: u64 = 0xc3a5_c85c_97cb_3127;
    const K1: u64 = 0xb492_b66f_be98_f273;
    const K2: u64 = 0x9ae1_6a3b_2f90_404f;
    const K3: u64 = 0xc949_d7c7_509e_6557;
    const MUL: u64 = 0x9ddf_ea08_eb38_2d69;

    /// Rechnet mit Überlauf wie das Original.
    use std::num::Wrapping as W;

    fn at(s: &[u8], i: usize) -> W<u64> {
        W(u64::from_le_bytes(s[i..i + 8].try_into().unwrap()))
    }

    fn at32(s: &[u8], i: usize) -> W<u64> {
        W(u32::from_le_bytes(s[i..i + 4].try_into().unwrap()).into())
    }

    fn rot(v: W<u64>, n: u32) -> W<u64> {
        W(v.0.rotate_right(n))
    }

    fn mix(v: W<u64>) -> W<u64> {
        v ^ (v >> 47)
    }

    fn pair(u: W<u64>, v: W<u64>) -> W<u64> {
        mix((v ^ mix((u ^ v) * W(MUL))) * W(MUL)) * W(MUL)
    }

    fn weak(s: &[u8], i: usize, a: W<u64>, b: W<u64>) -> (W<u64>, W<u64>) {
        let (w, x, y, z) = (at(s, i), at(s, i + 8), at(s, i + 16), at(s, i + 24));
        let c = a + w;
        let b = rot(b + c + z, 21);
        let a = c + x + y;
        (a + z, b + rot(a, 44) + c)
    }

    fn half(s: &[u8], first: W<u64>, i: usize, z: W<u64>) -> (W<u64>, W<u64>) {
        let mut a = first;
        let b = rot(a + z, 52);
        let mut c = rot(a, 37);
        a += at(s, i);
        c += rot(a, 7);
        a += at(s, i + 8);
        (a + z, b + rot(a, 31) + c)
    }

    pub fn hash64(s: &[u8]) -> u64 {
        let n = s.len();
        let len = W(n as u64);
        match n {
            0 => K2,
            1..=3 => {
                let y = u32::from(s[0]) + (u32::from(s[n >> 1]) << 8);
                let z = n as u32 + (u32::from(s[n - 1]) << 2);
                (mix(W(y.into()) * W(K2) ^ W(z.into()) * W(K3)) * W(K2)).0
            }
            4..=8 => pair(len + (at32(s, 0) << 3), at32(s, n - 4)).0,
            9..=16 => {
                let b = at(s, n - 8);
                (pair(at(s, 0), rot(b + len, n as u32)) ^ b).0
            }
            17..=32 => {
                let (a, b, c, d) = (at(s, 0) * W(K1), at(s, 8), at(s, n - 8) * W(K2), at(s, n - 16) * W(K0));
                pair(rot(a - b, 43) + rot(c, 30) + d, a + rot(b ^ W(K3), 20) - c + len).0
            }
            33..=64 => {
                let (vf, vs) = half(s, at(s, 0) + (len + at(s, n - 16)) * W(K0), 8, at(s, 24));
                let (wf, ws) = half(s, at(s, 16) + at(s, n - 32), n - 24, at(s, n - 8));
                let r = mix((vf + ws) * W(K2) + (wf + vs) * W(K0));
                (mix(r * W(K0) + vs) * W(K2)).0
            }
            _ => {
                let (mut x, mut y, mut z) = (at(s, 0), at(s, n - 16) ^ W(K1), at(s, n - 56) ^ W(K0));
                let mut v = weak(s, n - 64, len, y);
                let mut w = weak(s, n - 32, len * W(K1), W(K0));
                z += mix(v.1) * W(K1);
                x = rot(z + x, 39) * W(K1);
                y = rot(y, 33) * W(K1);
                for i in (0..(n - 1) & !63).step_by(64) {
                    x = rot(x + y + v.0 + at(s, i + 16), 37) * W(K1);
                    y = rot(y + v.1 + at(s, i + 48), 42) * W(K1);
                    x ^= w.1;
                    y ^= v.0;
                    z = rot(z ^ w.0, 33);
                    v = weak(s, i, v.1 * W(K1), x + w.0);
                    w = weak(s, i + 32, z + w.1, y);
                    std::mem::swap(&mut z, &mut x);
                }
                pair(pair(v.0, w.0) + mix(y) * W(K1) + z, pair(v.1, w.1) + x).0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Von Windows abgefragt, während die Browser liefen.
    #[test]
    fn mozilla_as_measured() {
        for (dir, id) in [
            (r"C:\t\Zen\App", "A7EBD3584145743C"),
            (r"C:\t\Firefox\App", "973E683EC0A71FF1"),
            (r"C:\t2\Firefox\App", "544CD478CA17374D"),
            (r"C:\t2\Firefox\Beta", "CB27E8D082F0A9BF"),
            (r"C:\t2\Waterfox\App", "46A8C00737480281"),
            (r"C:\t\Portaject\Floorp\App", "F0AB336BA1BECADD"),
            (r"C:\t\Portaject\Floorp\Daylight", "6ECA41CAE002C37F"),
            (r"C:\t2\Thunderbird\App", "BB6E3FECD5AA03B1"),
            (r"C:\ein ganz langer Ordner mit Größe\und noch einer darunter\Firefox\App", "F9AE6E482C07A26B"),
        ] {
            assert_eq!(mozilla_id(Path::new(dir)), id, "{dir}");
        }
    }

    #[test]
    fn chromium_as_measured() {
        for (name, profile, id) in [
            ("Chrome", "Profile", "Chrome.BYK2T4VBVFR5IF3CNP3YCJGA.Profile.Default"),
            ("Brave", "Profile Nightly", "Brave.BYK2T4VBXVFR5IF3CNP3YCJGA.ProfileNightly.Default"),
            ("MSEdgeInternal", "Profile Beta", "MSEdgeInternal.VFR5IF3CNP3YCJGA.ProfileBeta.Default"),
            ("Vivaldi", r"D:\x\Profile Snapshot", "Vivaldi.BYK2T4VVFR5IF3CNP3YCJGA.ProfileSnapshot.Default"),
        ] {
            assert_eq!(chromium_id(name, "S-1-5-21-2047949552-857980807-821054962-504", profile).as_deref(), Some(id));
        }
        assert_eq!(chromium_id("Chrome", "S-1-5-21-1", ""), None, "sonst wäre es die des installierten");
    }

    /// Zwei Einträge mit derselben Kennung hielte Windows für dieselbe Anwendung.
    #[test]
    fn every_application_has_its_own() {
        let base = crate::testutil::testdir("taskbar_ids");
        let ids: std::collections::BTreeSet<_> = crate::apps::all().map(|s| app_id(s, &s.app_dir(&base))).collect();
        assert_eq!(ids.len(), crate::apps::all().count());
        assert!(ids.iter().all(|id| id.len() <= 128 && !id.contains(' ')), "{ids:?}");
    }

    #[test]
    fn base32_as_in_the_standard() {
        assert_eq!([base32(b""), base32(b"f"), base32(b"foobar")], ["", "MY", "MZXW6YTBOI"]);
    }

    #[test]
    fn this_user_has_an_id() {
        assert!(user_sid().unwrap().starts_with("S-1-"));
    }
}
