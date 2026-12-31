//! Kleine Win32-Helfer ohne Fensterlogik.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, SetForegroundWindow, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
};

/// Art der Meldung, bestimmt das Symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MbKind {
    Error,
    Warning,
    Info,
}

/// UTF-16 mit abschließendem Nullzeichen.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Zeigt ein Meldungsfenster und wartet auf "OK".
pub fn message_box(title: &str, text: &str, kind: MbKind) {
    message_box_owned(std::ptr::null_mut(), title, text, kind);
}

/// Wie `message_box`, aber modal zu `owner` (darf null sein).
pub fn message_box_owned(owner: HWND, title: &str, text: &str, kind: MbKind) {
    let icon = match kind {
        MbKind::Error => MB_ICONERROR,
        MbKind::Warning => MB_ICONWARNING,
        MbKind::Info => MB_ICONINFORMATION,
    };
    let (title, text) = (wide(title), wide(text));
    // SAFETY: beide Puffer sind nullterminiert und leben bis nach dem Aufruf.
    unsafe {
        MessageBoxW(owner, text.as_ptr(), title.as_ptr(), MB_OK | icon);
    }
}

/// Holt ein eigenes Fenster nach vorn, auch wenn gerade Windows selbst gefragt hat. Das darf nur, von wem die letzte Eingabe kam,
/// deshalb davor eine Mausbewegung um null Punkte.
pub fn to_front(hwnd: isize) {
    // SAFETY: `INPUT` besteht nur aus Zahlen, ein ungültiges Fenster lehnt Windows ab.
    unsafe {
        let mut still: INPUT = std::mem::zeroed();
        still.r#type = INPUT_MOUSE;
        SendInput(1, &still, size_of::<INPUT>() as i32);
        SetForegroundWindow(hwnd as HWND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_endet_mit_null() {
        assert_eq!(wide("Aü"), [0x41, 0xFC, 0]);
        assert_eq!(wide(""), [0]);
    }
}
