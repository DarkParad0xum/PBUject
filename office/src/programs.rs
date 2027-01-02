//! Die Programme von LibreOffice.

use crate::install::app_dir;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Program {
    Writer,
    Calc,
    Impress,
    Draw,
    Base,
    Math,
}

impl Program {
    pub const ALL: [Program; 6] = [Program::Writer, Program::Calc, Program::Impress, Program::Draw, Program::Base, Program::Math];
    /// Sind immer installiert. Haben alle eine Verknüpfung, gilt der Haken dafür als gesetzt.
    pub const MAIN: [Program; 4] = [Program::Writer, Program::Calc, Program::Impress, Program::Draw];

    /// Eigenname, in jeder Sprache gleich.
    pub fn title(self) -> &'static str {
        match self {
            Program::Writer => "Writer",
            Program::Calc => "Calc",
            Program::Impress => "Impress",
            Program::Draw => "Draw",
            Program::Base => "Base",
            Program::Math => "Math",
        }
    }

    fn exe_name(self) -> &'static str {
        match self {
            Program::Writer => "swriter.exe",
            Program::Calc => "scalc.exe",
            Program::Impress => "simpress.exe",
            Program::Draw => "sdraw.exe",
            Program::Base => "sbase.exe",
            Program::Math => "smath.exe",
        }
    }

    pub fn exe(self, root: &Path) -> PathBuf {
        app_dir(root).join("program").join(self.exe_name())
    }

    /// Unter dieser Kennung gruppiert Windows die Fenster in der Taskleiste, LibreOffice setzt sie selbst.
    pub fn app_id(self) -> String {
        format!("TheDocumentFoundation.LibreOffice.{}", self.title())
    }

    pub fn start(self, root: &Path) -> std::io::Result<()> {
        run(&self.exe(root))
    }
}

/// Das Startcenter mit allen Programmen und den letzten Dokumenten.
pub fn start_center(root: &Path) -> std::io::Result<()> {
    run(&start_center_exe(root))
}

pub fn start_center_exe(root: &Path) -> PathBuf {
    app_dir(root).join("program").join("soffice.exe")
}

fn run(exe: &Path) -> std::io::Result<()> {
    let mut cmd = Command::new(exe);
    // Aus einem anderen LibreOffice geerbt, liefe sonst dieses
    for name in crate::install::INHERITED {
        cmd.env_remove(name);
    }
    cmd.spawn().map(drop)
}
