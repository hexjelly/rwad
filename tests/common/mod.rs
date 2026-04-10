use std::path::PathBuf;

pub fn get_test_wad_path(filename: &str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/common/fixtures");
    path.push(filename);
    path
}
