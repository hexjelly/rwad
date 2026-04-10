use std::fmt;

/// The kind of WAD file, as determined by its 4-byte magic identifier.
///
/// Only `IWAD` and `PWAD` are defined by the original Doom specification.
/// The `Unknown` variant preserves the raw bytes for any non-standard magic,
/// allowing callers to inspect or reject them explicitly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WadKind {
    /// Internal WAD — the primary game data file (e.g. `doom.wad`).
    Iwad,
    /// Patch WAD — a mod or addon layered on top of an IWAD.
    Pwad,
    /// Any other 4-byte magic encountered in the wild.
    Unknown([u8; 4]),
}

impl WadKind {
    pub(super) fn from_magic(magic: &[u8; 4]) -> Self {
        match magic {
            b"IWAD" => WadKind::Iwad,
            b"PWAD" => WadKind::Pwad,
            other => WadKind::Unknown(*other),
        }
    }

    /// Returns the 4-byte magic identifier for this WAD kind.
    pub fn magic(&self) -> [u8; 4] {
        match self {
            WadKind::Iwad => *b"IWAD",
            WadKind::Pwad => *b"PWAD",
            WadKind::Unknown(magic) => *magic,
        }
    }
}

impl fmt::Display for WadKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WadKind::Iwad => f.write_str("IWAD"),
            WadKind::Pwad => f.write_str("PWAD"),
            WadKind::Unknown(bytes) => write!(f, "{:?}", bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wad_kind_from_known_magic() {
        assert_eq!(WadKind::from_magic(b"IWAD"), WadKind::Iwad);
        assert_eq!(WadKind::from_magic(b"PWAD"), WadKind::Pwad);
    }

    #[test]
    fn wad_kind_unknown_preserves_bytes() {
        let magic = *b"XWAD";
        assert_eq!(WadKind::from_magic(&magic), WadKind::Unknown(magic));
    }

    #[test]
    fn wad_kind_display() {
        assert_eq!(WadKind::Iwad.to_string(), "IWAD");
        assert_eq!(WadKind::Pwad.to_string(), "PWAD");
        assert_eq!(WadKind::Unknown(*b"XWAD").to_string(), "[88, 87, 65, 68]");
    }
}
