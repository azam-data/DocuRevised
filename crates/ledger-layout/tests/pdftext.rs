//! P10-S1 (D7): what `pdftotext -layout` makes of our tables. Goldens live in
//! `tests/pdftext/`; run with `UPDATE_GOLDEN=1` to rewrite them after a change
//! you checked by eye. Needs poppler-utils (`pdftotext`, `pdfdetach`): skipped
//! when missing, except in CI where its absence is an error.
use std::path::{Path, PathBuf};
use std::process::Command;

use ledger_calc::Calc;
use ledger_layout::{Compiler, pdf_attachments, plain_text, typst_source};
use ledger_model::{Document, sample};

fn have_poppler() -> bool {
    let ok = Command::new("pdftotext").arg("-v").output().is_ok();
    assert!(ok || std::env::var_os("CI").is_none(), "poppler-utils is not installed (CI needs it)");
    ok
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pdftext")
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ledger-pdftext-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

/// The PDF of `source` run through `pdftotext -layout`.
fn extract(source: &str, name: &str) -> (PathBuf, String) {
    let pdf = Compiler::new().pdf(source).expect("compiles");
    let path = scratch(&format!("{name}.pdf"));
    std::fs::write(&path, pdf).unwrap();
    let out = Command::new("pdftotext").arg("-layout").arg(&path).arg("-").output().expect("pdftotext runs");
    assert!(out.status.success());
    (path, String::from_utf8(out.stdout).unwrap())
}

/// Each line as its cells joined by ` | `: the cells and their order are what
/// matters, not how many spaces poppler puts between them (that varies by version).
fn normalised(text: &str) -> String {
    text.lines().map(|l| fields(l).join(" | ")).collect::<Vec<_>>().join("\n")
}

/// Compare with the golden file `name.txt`.
fn golden(name: &str, got: &str) {
    let file = dir().join(format!("{name}.txt"));
    let got = normalised(got);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("missing golden {}; run with UPDATE_GOLDEN=1", file.display()));
    assert_eq!(want.trim_end(), got.trim_end(), "pdftotext -layout of {name} changed (UPDATE_GOLDEN=1 rewrites the golden)");
}

fn sample_source() -> (Document, Calc, String) {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let src = typst_source(&doc, &calc);
    (doc, calc, src)
}

/// Fields of a line, split where there are two or more spaces.
fn fields(line: &str) -> Vec<&str> {
    line.split("  ").map(str::trim).filter(|s| !s.is_empty()).collect()
}

#[test]
fn sample_tables_read_row_by_row() {
    if !have_poppler() {
        return;
    }
    let (_, _, src) = sample_source();
    let (_, text) = extract(&src, "sample");
    golden("sample", &text);
    // One row, one line; cells apart; numbers whole.
    let row = text.lines().find(|l| l.contains("Term deposit")).expect("row");
    assert_eq!(fields(row), ["Term deposit", "5,10,420.80", "46.5%", "7.25%", "7.00%", "0.25%"]);
    let row = text.lines().find(|l| l.contains("3 to 12 months")).expect("row");
    assert_eq!(fields(row), ["3 to 12 months", "2,410.25", "-", "120.50", "2,530.75", "2,875.00", "180.00", "35.00", "3,090.00"]);
}

/// Tables written straight in Typst, to push on what the sample does not: a
/// wrapping text column, ligature words, a dense numeric table, dates and
/// negative numbers.
fn stress_source() -> String {
    let prelude = typst_source(&Document::new("t"), &Calc::new(&Document::new("t")));
    let mut s = prelude;
    s.push_str(
        r#"
#ledger-table(
  widths: (auto, auto, auto, auto, auto, auto, auto, auto, auto),
  header: 1,
  size: 10pt,
  (
    (("Line", "l"), ("Jan", "r"), ("Feb", "r"), ("Mar", "r"), ("Apr", "r"), ("May", "r"), ("Jun", "r"), ("Jul", "r"), ("Aug", "r")),
    (("Deposits", "l"), ("12,34,56,789.55", "r"), ("12,34,56,790.55", "r"), ("12,34,56,791.55", "r"), ("12,34,56,792.55", "r"), ("12,34,56,793.55", "r"), ("12,34,56,794.55", "r"), ("12,34,56,795.55", "r"), ("12,34,56,796.55", "r")),
    (("Advances", "l"), ("(98,765.40)", "r"), ("(98,766.40)", "r"), ("(98,767.40)", "r"), ("(98,768.40)", "r"), ("(98,769.40)", "r"), ("(98,770.40)", "r"), ("(98,771.40)", "r"), ("(98,772.40)", "r")),
  ),
)

#ledger-table(
  widths: (3, 1, 1),
  header: 1,
  (
    (("Office", "l"), ("As of", "c"), ("Amount", "r")),
    (("Financial office efficiency report for the northern sub-branches and their affiliated offices", "l"), ("26-Nov-2026", "c"), ("1,234.50", "r")),
    (("Official fiscal affiliate", "l"), ("01-Dec-2026", "c"), ("(0.25%)", "r")),
  ),
)
"#,
    );
    s
}

#[test]
fn dense_numbers_dates_ligatures_and_wrapped_text_keep_their_shape() {
    if !have_poppler() {
        return;
    }
    let (_, text) = extract(&stress_source(), "stress");
    golden("stress", &text);
    let row = text.lines().find(|l| l.contains("Deposits")).expect("row");
    assert_eq!(fields(row).len(), 9, "all nine cells on one line, apart: {row:?}");
    assert!(row.contains("12,34,56,789.55") && row.contains("12,34,56,796.55"));
    let row = text.lines().find(|l| l.contains("Advances")).expect("row");
    assert_eq!(fields(row).len(), 9);
    assert!(row.contains("(98,765.40)"));
    // Ligatures are off: plain letters, so a search for "financial" finds it.
    for word in ["Financial", "office", "efficiency", "Official", "fiscal", "affiliate"] {
        assert!(text.contains(word), "{word} extracts as plain letters");
    }
    // A date is never split at its hyphens.
    assert!(text.contains("26-Nov-2026") && text.contains("01-Dec-2026"));
}

#[test]
fn every_table_is_attached_as_csv_with_the_shown_values() {
    if !have_poppler() {
        return;
    }
    let (doc, calc, src) = sample_source();
    let (path, _) = extract(&(src + &pdf_attachments(&doc, &calc)), "attached");
    let list = Command::new("pdfdetach").arg("-list").arg(&path).output().expect("pdfdetach runs");
    let list = String::from_utf8(list.stdout).unwrap();
    for name in ["Deposits.csv", "Maturity.csv", "Rates.csv"] {
        assert!(list.contains(name), "{name} is attached: {list}");
    }
    // What goes into each file: the shown values, commas quoted.
    let rates = doc.tables.values().find(|t| t.name == "Rates").expect("table");
    let csv = ledger_layout::table_csv(&calc, rates);
    let line = csv.lines().find(|l| l.starts_with("Term deposit")).expect("row");
    assert_eq!(line, "Term deposit,\"5,10,420.80\",46.5%,7.25%,7.00%,0.25%");
}

#[test]
fn plain_text_export_aligns_tables_and_shows_field_values() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let text = plain_text(&doc, &calc);
    let row = text.lines().find(|l| l.contains("Term deposit")).expect("row");
    assert_eq!(fields(row), ["Term deposit", "5,10,420.80", "46.5%", "7.25%", "7.00%", "0.25%"]);
    // Numbers line up on their right edge.
    let at = |name: &str| text.lines().find(|l| l.starts_with(name)).map(|l| l.find("5,10,420.80").or(l.find("4,52,310.25")).unwrap() + 11);
    assert_eq!(at("Savings"), at("Term deposit"));
    assert!(text.contains("Total deposits stand at 1,23,45,679.00 taka."), "a field is its value");
    assert!(text.contains("[Chart: Deposits by branch]"));
    golden_txt(&text);
}

/// The plain-text export is itself checked against a golden (no poppler needed).
fn golden_txt(text: &str) {
    let file = dir().join("sample-export.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("missing golden {}; run with UPDATE_GOLDEN=1", file.display()));
    assert_eq!(want, text, "plain text export changed (UPDATE_GOLDEN=1 rewrites the golden)");
}
