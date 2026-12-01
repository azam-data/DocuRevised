//! Opening any bytes must return `Ok` or `Err`, never panic or run out of memory.
//!
//! Run (nightly, `cargo install cargo-fuzz` once) from `crates/ledger-io`:
//!   cargo +nightly fuzz run open -- -max_len=65536
//! Seed it with the fixtures: `cp tests/fixtures/v*/report.ldg fuzz/corpus/open/`.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = ledger_io::open_reader(std::io::Cursor::new(data));
});
