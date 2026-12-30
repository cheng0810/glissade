//! Looking for a new version. Not on Linux yet, so none is ever found.
pub fn redirect(_address: &str) -> Option<String> {
    None
}

pub fn download(_address: &str, _most: usize, _step: impl FnMut(f32) -> bool) -> Option<Vec<u8>> {
    None
}

pub fn sha256(_data: &[u8]) -> Option<String> {
    None
}
