#![no_main]
//! Bencode decoding of untrusted bytes: never panics, and anything accepted re-encodes to something that
//! decodes to the same value.

use libfuzzer_sys::fuzz_target;
use rlibtorrent::Entry;

fuzz_target!(|data: &[u8]| {
    if let Ok(entry) = Entry::decode(data) {
        let again = Entry::decode(&entry.encode()).expect("re-encoded value must decode");
        assert_eq!(entry, again);
    }
});
