//! An die Taskleiste anheften. Windows erlaubt das nur einem Programm für sich selbst, deshalb startet sich das Fenster dafür
//! noch einmal mit der Kennung der gewünschten Anwendung: `--pin writer`. Gefragt wird der Benutzer von Windows.

use super::shortcuts::{ensure_in_start_menu, win_err, Entry};
use crate::error::Result;
use crate::programs::Program;
use windows::core::{factory, IUnknown, Interface, GUID, HSTRING};
use windows::Win32::System::WinRT::IActivationFactory;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::UI::Shell::TaskbarManager;

/// `ITaskbarManagerDesktopAppSupportStatics`. Fehlt diese Schnittstelle, gilt das Anheften nur für Programme aus dem Store.
const DESKTOP_APPS: GUID = GUID::from_u128(0xcdfefd63_e879_4134_b9a7_8283f05f9480);

/// Bietet dieses Windows das Anheften an?
pub fn available() -> bool {
    let ask = || -> windows::core::Result<bool> {
        let factory = factory::<TaskbarManager, IActivationFactory>()?;
        let mut found = std::ptr::null_mut();
        // SAFETY: gültiger Ausgabezeiger, eine gefundene Schnittstelle wird mit `from_raw` übernommen und freigegeben.
        unsafe {
            factory.query(&DESKTOP_APPS, &mut found).ok()?;
            drop(IUnknown::from_raw(found));
        }
        TaskbarManager::GetDefault()?.IsSupported()
    };
    ask().unwrap_or(false)
}

pub fn from_arg(name: &str) -> Option<Program> {
    Program::ALL.into_iter().find(|p| p.title().eq_ignore_ascii_case(name))
}

/// Womit das kleine Fenster endet: angeheftet, oder in Windows mit Nein beantwortet
pub const PINNED: i32 = 0;
pub const DECLINED: i32 = 3;

/// Öffnet das kleine Fenster zum Anheften in einem eigenen Prozess, er endet mit einer dieser Zahlen.
pub fn request(name: &str) -> std::io::Result<std::process::Child> {
    std::process::Command::new(std::env::current_exe()?).args(["--pin", name]).spawn()
}

/// Gibt diesem Prozess die Kennung der Anwendung, vor dem ersten Fenster.
pub fn become_app(e: &Entry) -> Result<()> {
    ensure_in_start_menu(e)?;
    // SAFETY: Text endet mit null.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(e.app_id.as_deref().unwrap_or_default())) }.map_err(win_err)
}

/// Fragt Windows, `done` bekommt die Antwort des Benutzers. Nur aus einem Klick in einem Fenster im Vordergrund.
pub fn ask_windows(done: impl Fn(Result<bool>) + Send + 'static) -> Result<()> {
    let start = || -> windows::core::Result<()> {
        let operation = TaskbarManager::GetDefault()?.RequestPinCurrentAppAsync()?;
        operation.when(move |r| done(r.map_err(win_err)))
    };
    start().map_err(win_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programme_nach_namen() {
        assert_eq!([from_arg("writer"), from_arg("Draw"), from_arg("base"), from_arg("quatsch"), from_arg("")], [Some(Program::Writer), Some(Program::Draw), Some(Program::Base), None, None]);
    }

    #[test]
    fn fragen_stuerzt_nicht_ab() {
        println!("Anheften angeboten: {}", available());
    }
}
