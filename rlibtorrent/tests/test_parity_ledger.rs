//! Keeps docs/PARITY.md honest: every row has a valid status, ported rows name a Rust item that exists in
//! the sources, n/a rows give a reason, and the committed ledger agrees with the machine-readable rows.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn rust_sources() -> String {
    fn walk(dir: &Path, out: &mut String) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push_str(&std::fs::read_to_string(&p).unwrap());
                out.push('\n');
            }
        }
    }
    let mut s = String::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut s);
    s
}

struct Row {
    java: String,
    status: String,
    detail: String,
}

fn rows() -> Vec<Row> {
    let text =
        std::fs::read_to_string(repo().join("docs/parity-rows.tsv")).expect("docs/parity-rows.tsv");
    text.lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 5, "malformed row: {l}");
            Row {
                java: f[0].to_string(),
                status: f[3].to_string(),
                detail: f[4].to_string(),
            }
        })
        .collect()
}

#[test]
fn test_every_row_has_a_valid_status() {
    for r in rows() {
        assert!(
            ["ported", "n/a", "todo"].contains(&r.status.as_str()),
            "{}: bad status {}",
            r.java,
            r.status
        );
    }
}

#[test]
fn test_ported_and_not_applicable_rows_carry_a_path_or_a_reason() {
    for r in rows() {
        if r.status != "todo" {
            assert!(
                !r.detail.trim().is_empty(),
                "{} is {} without a detail",
                r.java,
                r.status
            );
        }
    }
}

#[test]
fn test_ported_rows_name_rust_items_that_exist() {
    let src = rust_sources();
    for r in rows().iter().filter(|r| r.status == "ported") {
        let tokens: Vec<&str> = r.detail.split(" / ").map(str::trim).collect();
        let mut owner: Option<String> = None;
        for t in tokens {
            let ident_tail = |s: &str| {
                s.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or("")
                    .to_string()
            };
            if let Some(rest) = t.strip_prefix("rlibtorrent::") {
                let parts: Vec<&str> = rest.split("::").collect();
                match parts.len() {
                    1 => {
                        let name = ident_tail(parts[0]);
                        assert!(
                            src.contains(&format!("struct {name}"))
                                || src.contains(&format!("enum {name}"))
                                || src.contains(&format!("fn {name}"))
                                || src.contains(&format!("    {name}("))
                                || src.contains(&format!("mod {name}"))
                                || src.contains(&format!("const {name}")),
                            "{}: no item {name}",
                            r.java
                        );
                        owner = Some(name);
                    }
                    _ => {
                        let (ty, member) = (parts[0].to_string(), ident_tail(parts[1]));
                        if !member.is_empty() {
                            check_member(&src, &r.java, &member);
                        }
                        owner = Some(ty);
                    }
                }
            } else if owner.is_some() && t.chars().all(|c| c.is_alphanumeric() || c == '_') {
                check_member(&src, &r.java, t);
            }
        }
    }
}

fn check_member(src: &str, java: &str, member: &str) {
    let upper = member.to_uppercase();
    assert!(
        src.contains(&format!("fn {member}"))
            || src.contains(&format!("struct {member}"))
            || src.contains(&format!("enum {member}"))
            || src.contains(&format!("type {member}"))
            || src.contains(&format!("    {member}, "))
            || src.contains(&format!("    {member} {{"))
            || src.contains(&format!("    {member},\n"))
            || src.contains(&format!("const {upper}"))
            || src.contains(&format!("{upper} = "))
            || src.contains(&format!("pub {member}:")),
        "{java}: no Rust item named {member}"
    );
}

#[test]
fn test_committed_ledger_totals_match_the_rows() {
    let rows = rows();
    let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
    let md = std::fs::read_to_string(repo().join("docs/PARITY.md")).expect("docs/PARITY.md");
    for (label, n) in [
        ("ported", count("ported")),
        ("n/a", count("n/a")),
        ("todo", count("todo")),
        ("total", rows.len()),
    ] {
        let line = format!("| {label} | {n} |");
        assert!(
            md.contains(&line),
            "PARITY.md is stale ({line} missing): run `make parity`"
        );
    }
}
