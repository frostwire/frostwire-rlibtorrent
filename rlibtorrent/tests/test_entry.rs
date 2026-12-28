//! Bencode: round trips, canonical form, and hostile input.

use rlibtorrent::Entry;

#[test]
fn test_round_trip_of_every_kind() {
    let e = Entry::dict()
        .with("n", Entry::Int(-42))
        .with("s", Entry::string("spam"))
        .with("raw", Entry::Bytes(vec![0, 255, 7]))
        .with(
            "l",
            Entry::List(vec![Entry::Int(1), Entry::string("x"), Entry::dict()]),
        );
    let bytes = e.encode();
    assert_eq!(Entry::decode(&bytes).unwrap(), e);
    assert_eq!(e.get("n").and_then(Entry::as_int), Some(-42));
    assert_eq!(
        e.get("raw").and_then(Entry::as_bytes),
        Some(&[0u8, 255, 7][..])
    );
    assert_eq!(e.get("raw").and_then(Entry::as_str), None);
    assert_eq!(
        e.get("l").and_then(Entry::as_list).map(<[Entry]>::len),
        Some(3)
    );
    assert!(e.as_dict().is_some());
    assert!(e.get("missing").is_none());
}

#[test]
fn test_dictionary_keys_are_sorted_when_encoding() {
    let e = Entry::dict()
        .with("b", Entry::Int(2))
        .with("a", Entry::Int(1));
    assert_eq!(e.encode(), b"d1:ai1e1:bi2ee");
}

#[test]
fn test_rejects_malformed_input_without_panicking() {
    for bad in [
        &b""[..],
        b"i",
        b"ie",
        b"i-e",
        b"i-0e",
        b"i03e",
        b"i1",
        b"l",
        b"d",
        b"d1:a",
        b"5:abc",
        b"-1:a",
        b"03:abc",
        b"x",
        b"i99999999999999999999e",
        b"4294967296:a",
        b"l1:a",
        b"d1:ai1e",
        b"i1ei2e",
        b"1:",
        b"99999999999999999999999:a",
    ] {
        assert!(
            Entry::decode(bad).is_err(),
            "{:?} should be rejected",
            String::from_utf8_lossy(bad)
        );
    }
}

#[test]
fn test_nesting_depth_is_limited() {
    let mut deep = vec![b'l'; rlibtorrent::entry::MAX_DEPTH + 50];
    deep.extend(vec![b'e'; rlibtorrent::entry::MAX_DEPTH + 50]);
    assert!(Entry::decode(&deep).is_err());
    let mut ok = vec![b'l'; 20];
    ok.extend(vec![b'e'; 20]);
    assert!(Entry::decode(&ok).is_ok());
}

#[test]
fn test_decode_prefix_reports_consumed_bytes() {
    let (e, used) = Entry::decode_prefix(b"i7eTRAILING").unwrap();
    assert_eq!((e, used), (Entry::Int(7), 3));
    assert!(Entry::decode(b"i7eX").is_err());
}

#[test]
fn test_with_on_a_non_dictionary_is_a_no_op() {
    assert_eq!(Entry::Int(1).with("a", Entry::Int(2)), Entry::Int(1));
}

/// `Display` renders every kind readably, nests, and falls back to hex for binary strings.
#[test]
fn test_display_renders_nested_entries_readably() {
    assert_eq!(Entry::Int(-7).to_string(), "-7");
    assert_eq!(Entry::string("hi").to_string(), "\"hi\"");
    assert_eq!(Entry::Bytes(vec![1, 255]).to_string(), "0x01ff");
    assert_eq!(Entry::List(vec![]).to_string(), "[]");
    assert_eq!(Entry::dict().to_string(), "{}");
    let nested = Entry::dict().with(
        "a",
        Entry::List(vec![Entry::dict().with("b", Entry::Int(1))]),
    );
    assert_eq!(nested.to_string(), "{\"a\": [{\"b\": 1}]}");
}

#[test]
fn test_string_round_trip_preserves_embedded_nul() {
    let encoded = Entry::string("a\0b").encode();
    assert_eq!(encoded, b"3:a\0b");
    assert_eq!(Entry::decode(&encoded).unwrap().as_str(), Some("a\0b"));
}

#[test]
fn test_live_dictionary_and_list_edits_are_encoded() {
    let mut e = Entry::decode(b"d1:ai1e1:b3:xyz1:cli2eee").unwrap();
    let Entry::Dict(d) = &mut e else {
        panic!("expected dictionary")
    };
    assert_eq!(
        d.keys().map(Vec::as_slice).collect::<Vec<_>>(),
        [b"a", b"b", b"c"]
    );
    assert_eq!(d.values().count(), 3);
    assert!(d.values().any(|v| v == &Entry::Int(1)));
    assert_eq!(d.remove(b"b".as_slice()), Some(Entry::string("xyz")));
    for (key, value) in d {
        if key == b"a" {
            *value = Entry::Int(42);
        } else if let Entry::List(items) = value {
            items.push(Entry::string("abc"));
            assert_eq!(items.remove(0), Entry::Int(2));
        }
    }
    assert_eq!(e.encode(), b"d1:ai42e1:cl3:abcee");
    let same = Entry::decode(&e.encode()).unwrap();
    assert_eq!(e, same);
    assert_eq!(e.as_dict(), same.as_dict());
    assert_ne!(e, Entry::decode(b"d1:ai43e1:cl3:abcee").unwrap());
    assert_ne!(Entry::Int(1), Entry::string("1"));
}
