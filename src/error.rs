//! Einheitlicher Fehlertyp: ein fertiger Text für den Benutzer, in der Sprache der Oberfläche.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct PortableError(pub String);

impl fmt::Display for PortableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PortableError {}

impl From<std::io::Error> for PortableError {
    fn from(e: std::io::Error) -> Self {
        PortableError(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, PortableError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_gibt_den_text_aus() {
        assert_eq!(PortableError("kaputt".into()).to_string(), "kaputt");
    }

    #[test]
    fn io_fehler_wird_zum_text() {
        let io = std::io::Error::new(std::io::ErrorKind::Other, "Platte voll");
        let e: PortableError = io.into();
        assert_eq!(e.0, "Platte voll");
    }
}
