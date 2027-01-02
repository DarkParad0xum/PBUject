//! Werkzeug für `build.ps1`, kommt nicht ins Paket: signiert die Zip einer Ausgabe.
//!
//!     signieren --key <datei>                              legt einen Schlüssel an, nie über einen vorhandenen
//!     signieren <zip> <version> <schlüssel> <update.json>

use ed25519_dalek::SigningKey;
use portaject::selfupdate::{hex, Info};
use sha2::{Digest, Sha256};
use std::io::Write;
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn new_key(path: &str) -> Result<String, String> {
    let mut seed = [0u8; 32];
    // SAFETY: Zeiger und Länge gehören zu `seed`
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), seed.as_mut_ptr(), 32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status != 0 {
        return Err(format!("BCryptGenRandom: {status:#x}"));
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(text)?;
    writeln!(file, "{}", hex(&seed)).map_err(text)?;
    Ok(hex(&SigningKey::from_bytes(&seed).verifying_key().to_bytes()))
}

fn sign(zip: &str, version: &str, key: &str, out: &str) -> Result<String, String> {
    let seed = std::fs::read_to_string(key).map_err(text)?;
    let seed: Option<Vec<u8>> = (0..32).map(|i| seed.trim().get(2 * i..2 * i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect();
    let seed: [u8; 32] = seed.and_then(|s| s.try_into().ok()).ok_or("kein Schlüssel")?;
    let data = std::fs::read(zip).map_err(text)?;
    let info = Info::sign(version, data.len() as u64, &hex(&Sha256::digest(&data)), &SigningKey::from_bytes(&seed));
    // Genau so liest es das Programm, auch der Schlüssel muss zu ihm passen
    let checked = Info::read(info.to_json().as_bytes(), portaject::selfupdate::PUBLIC_KEY).map_err(text)?;
    if info.zip_name() != std::path::Path::new(zip).file_name().unwrap_or_default().to_string_lossy() {
        return Err(format!("die Zip muss {} heißen", info.zip_name()));
    }
    std::fs::write(out, checked.to_json()).map_err(text)?;
    Ok(format!("{out}: {version}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--key", path] => new_key(path),
        [zip, version, key, out] => sign(zip, version, key, out),
        _ => Err("signieren --key <datei> | <zip> <version> <schlüssel> <update.json>".into()),
    };
    match result {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
