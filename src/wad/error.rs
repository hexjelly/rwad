use thiserror::Error;

#[derive(Error, Debug)]
pub enum WadError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Binary parsing error: {0}")]
    Parse(#[from] binrw::Error),

    #[error(
        "lump '{name}' at offset {offset:#010x} with size {size} extends beyond file length {file_len}"
    )]
    LumpOutOfBounds {
        name: String,
        offset: usize,
        size: usize,
        file_len: usize,
    },

    #[error("invalid WAD magic: {0:?} (expected b\"IWAD\" or b\"PWAD\")")]
    InvalidMagic([u8; 4]),

    #[error(
        "WAD directory at offset {offset:#010x} requires {required} bytes but file is only {file_len} bytes"
    )]
    DirectoryOutOfBounds {
        offset: usize,
        required: usize,
        file_len: usize,
    },
}
