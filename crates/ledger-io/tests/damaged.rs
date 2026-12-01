//! P7-S3: a damaged file never panics. Both the zip bytes and the JSON inside
//! (with the zip checksums made good again) are mutated, so the reader's JSON and
//! document code is reached, not just the zip layer. The same inputs are what the
//! `cargo fuzz` target in `crates/ledger-io/fuzz` explores for longer.

use std::io::{Cursor, Read, Write};
use std::path::Path;

use ledger_io::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

fn fixture(version: u32) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/v{version}/report.ldg"))).unwrap()
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            (f.name().unwrap().to_string(), buf)
        })
        .collect()
}

fn zip_up(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

const REPLACEMENTS: [&str; 12] = ["null", "-1", "0", "18446744073709551615", "1e999", "\"\"", "[]", "{}", "true", "\"=SUM(\"", "\"=[r1c1:\"", "[[[[[[[[[["];

/// Change a few things in a JSON text: bytes, whole values, truncation.
fn mutate_json(rng: &mut Rng, text: &[u8]) -> Vec<u8> {
    let mut t = text.to_vec();
    for _ in 0..=rng.below(4) {
        if t.is_empty() {
            break;
        }
        match rng.below(4) {
            0 => {
                let i = rng.below(t.len());
                t[i] = rng.next() as u8;
            }
            1 => {
                // Replace the value after some colon with something odd.
                let colons: Vec<usize> = t.iter().enumerate().filter(|(_, b)| **b == b':').map(|(i, _)| i).collect();
                if let Some(&c) = colons.get(rng.below(colons.len())) {
                    let end = t[c + 1..].iter().position(|b| matches!(b, b',' | b'}' | b']')).map_or(t.len(), |p| c + 1 + p);
                    let r = REPLACEMENTS[rng.below(REPLACEMENTS.len())];
                    t.splice(c + 1..end, r.bytes());
                }
            }
            2 => {
                let at = rng.below(t.len());
                t.truncate(at);
            }
            _ => {
                let (a, b) = (rng.below(t.len()), rng.below(t.len()));
                let (a, b) = (a.min(b), a.max(b));
                let chunk = t[a..b].to_vec();
                let at = rng.below(t.len());
                t.splice(at..at, chunk);
            }
        }
    }
    t
}

fn open_bytes(bytes: Vec<u8>) {
    // Ok or Err are both fine; a panic fails the test.
    let _ = open_reader(Cursor::new(bytes));
}

#[test]
fn damaged_json_inside_a_good_zip_never_panics() {
    let mut rng = Rng(0x01da_7a9e);
    for version in 1..=FORMAT_VERSION {
        let base = entries(&fixture(version));
        for _ in 0..1_000 {
            let mut e = base.clone();
            let n = rng.below(e.len());
            e[n].1 = mutate_json(&mut rng, &e[n].1);
            if rng.below(8) == 0 {
                e.remove(rng.below(e.len()));
            }
            open_bytes(zip_up(&e));
        }
    }
}

#[test]
fn damaged_zip_bytes_never_panic() {
    let mut rng = Rng(0x2bad_f11e);
    for version in 1..=FORMAT_VERSION {
        let base = fixture(version);
        for _ in 0..700 {
            let mut b = base.clone();
            match rng.below(3) {
                0 => {
                    for _ in 0..=rng.below(8) {
                        let i = rng.below(b.len());
                        b[i] = rng.next() as u8;
                    }
                }
                1 => b.truncate(rng.below(b.len())),
                _ => {
                    let a = rng.below(b.len());
                    let n = rng.below(64).min(b.len() - a);
                    b[a..a + n].fill(0);
                }
            }
            open_bytes(b);
        }
    }
}

#[test]
fn nonsense_never_panics() {
    let mut rng = Rng(7);
    open_bytes(vec![]);
    open_bytes(b"PK\x03\x04".to_vec());
    for _ in 0..500 {
        let n = rng.below(2_000);
        open_bytes((0..n).map(|_| rng.next() as u8).collect());
    }
}
