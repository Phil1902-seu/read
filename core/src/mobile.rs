use std::io::Cursor;

use crate::fingerprint::compute_rf1_from_reader;

#[uniffi::export]
pub fn fingerprint_bytes(bytes: Vec<u8>) -> String {
    let size = bytes.len() as u64;
    compute_rf1_from_reader(&mut Cursor::new(bytes), size)
        .expect("reading an in-memory cursor cannot fail")
}
