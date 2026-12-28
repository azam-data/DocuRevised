//! The `.ldg` file format: a zip of JSON files with a version manifest,
//! saved atomically with a backup of the previous version.
//!
//! Layout inside the zip:
//! - `manifest.json`: [`Manifest`]
//! - `document.json`: page setup, blocks, id generator
//! - `tables/<id>.json`: one [`Table`] each
//! - `charts/<id>.json`: one [`ChartSpec`] each

mod extras;
pub mod lock;
mod resilient;
pub mod xlsx_export;
pub mod source;
pub mod xlsx_formulas;
mod xlsx_format;
mod xlsx_rules;
pub mod xlsx_import;
pub mod docx_import;
pub mod html_import;
pub mod html_paste;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use ledger_model::{Block, BlockKind, CellInput, ChartSpec, Document, IdGen, Meta, PageSetup, StyleSheet, Table};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use extras::Extras;
pub use resilient::{SaveKind, SaveOptions, Saved, Stage, classify, save_resilient};
#[doc(hidden)]
pub use resilient::save_resilient_with;
use zip::write::SimpleFileOptions;

/// Format written by this build. 2: formulas store references by id (P3-S1).
/// 3: charts read a range by corner ids, with kind, titles, legend (P5-S1).
/// 4: picture blocks and pictures in two-column rows, files in `media/` (P9-S3).
/// 5: named ranges, `$` and whole-column references (P11-S6).
/// 6: conditional formatting rules (P11-S7); older apps keep them unread.
/// 7: row filters (P11-S8).
/// 8: tables that are not printed (P11-S9).
/// 9: data tables without a place on the page, and their tabs (P11-S10).
/// 10: links to the files tables are refreshed from (P12-S3).
/// 11: review comments (P18-S1).
/// 12: tracked changes (P18-S2).
pub const FORMAT_VERSION: u32 = 12;
/// Oldest app format that can still read what this build writes.
pub const MINIMUM_READER_VERSION: u32 = 3;
/// Oldest format this build can migrate from.
const OLDEST_READABLE: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: u32,
    pub minimum_reader_version: u32,
    /// The app that wrote the file, for support only.
    pub app: String,
}

impl Manifest {
    fn current() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            minimum_reader_version: MINIMUM_READER_VERSION,
            app: format!("ledger {}", env!("CARGO_PKG_VERSION")),
        }
    }

    /// The manifest for `doc`: a document with pictures needs a reader of format 4;
    /// one without stays readable by format 3 apps.
    fn for_doc(doc: &Document) -> Self {
        let min = if doc.review.is_some() {
            // An older app would edit the text and leave the records behind.
            12
        } else if !doc.comments.is_empty() {
            // An older app would drop the marks on text when it saves.
            11
        } else if uses_names(doc) {
            5
        } else if uses_pictures(doc) {
            4
        } else {
            MINIMUM_READER_VERSION
        };
        Self { minimum_reader_version: min, ..Self::current() }
    }
}

/// Named ranges, `$` marks and whole columns (P11-S6): a format 4 app would
/// drop the names and not understand the references.
fn uses_names(doc: &Document) -> bool {
    let formulas = doc.tables.values().flat_map(|t| {
        t.rows.iter().flat_map(move |&r| t.columns.iter().filter_map(move |c| match &t.cell(r, c.id)?.input {
            CellInput::Formula(f) => Some(f),
            _ => None,
        }))
    });
    let mut marked = !doc.names.is_empty();
    for f in formulas {
        ledger_model::formula::map_refs(f, |r| {
            marked |= r.abs != 0 || r.is_columns();
            String::new()
        });
    }
    marked
}

/// Pictures (P9-S3), cross-references (P9-S4), footnotes and contents blocks
/// (P9-S5): a format 3 app could not read them, so a file with them needs a format 4 reader.
fn uses_pictures(doc: &Document) -> bool {
    doc.blocks.iter().any(|b| match &b.kind {
        BlockKind::Image { .. } => true,
        BlockKind::Columns { left, right } => [left, right].into_iter().flatten().any(|c| c.image().is_some()),
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => {
            para.runs.iter().any(|r| matches!(r, ledger_model::Run::Ref { .. } | ledger_model::Run::Note { .. }))
        }
        BlockKind::Contents { .. } | BlockKind::SectionBreak { .. } | BlockKind::Shape { .. } => true,
        _ => false,
    })
}

/// The hyperlink targets some text run names.
fn used_links(doc: &Document) -> std::collections::BTreeMap<u32, ledger_model::Link> {
    let mut used = std::collections::BTreeMap::new();
    let before = before_review(doc);
    for b in doc.blocks.iter().chain(before.iter().flat_map(|d| &d.blocks)) {
        if let BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } = &b.kind {
            for r in &para.runs {
                if let ledger_model::Run::Text { style, .. } = r
                    && let Some(id) = style.link
                    && let Some(l) = doc.links.get(&id)
                {
                    used.insert(id, l.clone());
                }
            }
        }
    }
    used
}

/// The document rejecting every tracked change would give (P18-S2): what only
/// it uses is saved too.
fn before_review(doc: &Document) -> Option<Document> {
    doc.review.as_ref().filter(|r| !r.is_clean()).map(|_| ledger_model::review::original(doc))
}

/// Names of the pictures the document shows; only these are saved.
fn used_media(doc: &Document) -> std::collections::BTreeSet<String> {
    let mut v = std::collections::BTreeSet::new();
    let before = before_review(doc);
    for b in doc.blocks.iter().chain(before.iter().flat_map(|d| &d.blocks)) {
        match &b.kind {
            BlockKind::Image { image } => {
                v.insert(image.media.clone());
            }
            BlockKind::Columns { left, right } => {
                for i in [left, right].into_iter().flatten().filter_map(|c| c.image()) {
                    v.insert(i.media.clone());
                }
            }
            _ => {}
        }
    }
    v
}

#[derive(Debug, Error)]
pub enum FileError {
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    /// Saving failed in a way the user can act on.
    #[error("{}: {source}", .kind.explain())]
    Save { kind: SaveKind, source: io::Error },
    /// Another Ledger has this file open (text: who).
    #[error("this file is open in another Ledger window ({0})")]
    InUse(String),
    #[error("not a valid .ldg file: {0}")]
    Corrupt(String),
    #[error("this file needs a newer version of the app (format {0})")]
    NeedsNewerApp(u32),
    #[error("this file uses format {0}, which this version can no longer read")]
    TooOld(u32),
    #[error("the file on disk was written by a newer version (format {0}); save under a new name instead")]
    WouldOverwriteNewer(u32),
}

impl From<zip::result::ZipError> for FileError {
    fn from(e: zip::result::ZipError) -> Self {
        FileError::Corrupt(e.to_string())
    }
}

impl From<serde_json::Error> for FileError {
    fn from(e: serde_json::Error) -> Self {
        FileError::Corrupt(e.to_string())
    }
}

/// The result of opening a file.
#[derive(Debug)]
pub struct Opened {
    pub doc: Document,
    /// Written by a newer minor version (`format_version` above this build's, but
    /// readable). Fields and files this build does not know are kept in `extras`.
    pub from_newer: bool,
    /// What to hand back to [`save_with_extras`] so a save does not strip it.
    pub extras: Extras,
    /// The file itself was damaged and this came from `<name>.ldg.bak`.
    pub recovered_from_backup: bool,
    pub manifest: Manifest,
}

/// `document.json`: the document without its tables and charts.
#[derive(Serialize, Deserialize)]
struct DocumentFile {
    meta: Meta,
    page: PageSetup,
    blocks: Vec<Block>,
    ids: IdGen,
    #[serde(default, skip_serializing_if = "StyleSheet::is_default")]
    styles: StyleSheet,
    /// Hyperlink targets (P9-S11); only those a run uses are written.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    links: std::collections::BTreeMap<u32, ledger_model::Link>,
    /// Named ranges (P11-S6).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    names: std::collections::BTreeMap<String, String>,
    /// Conditional formatting (P11-S7).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rules: Vec<ledger_model::Rule>,
    /// Row filters (P11-S8).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    filters: std::collections::BTreeMap<ledger_model::TableId, ledger_model::TableFilter>,
    /// Where tables are refreshed from (P12-S3).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    sources: std::collections::BTreeMap<ledger_model::TableId, ledger_model::SourceLink>,
    /// Tables that are not printed (P11-S9).
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    unprinted: std::collections::BTreeSet<ledger_model::TableId>,
    /// The data view's tabs (P11-S10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tab_order: Vec<ledger_model::TableId>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    tab_colors: std::collections::BTreeMap<ledger_model::TableId, ledger_model::Rgb>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    comments: std::collections::BTreeMap<u32, ledger_model::comments::Comment>,
    /// Changes waiting to be accepted or rejected (P18-S2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review: Option<Box<ledger_model::review::Review>>,
    #[serde(default, skip_serializing_if = "is_default_language")]
    language: ledger_model::Language,
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

fn temp_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{suffix}-{}", std::process::id()));
    path.with_file_name(name)
}

/// Where a save can be stopped in tests, to prove a crash at that point is safe.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Stop half way through writing the temporary file.
    DuringTempWrite,
    /// Stop after the temporary file is complete, before anything is renamed.
    AfterTempWritten,
    /// Stop after the backup is updated, before the new file replaces the old.
    AfterBackup,
}

/// Save `doc` to `path` atomically, keeping the previous file as `<path>.bak`.
pub fn save(doc: &Document, path: &Path) -> Result<(), FileError> {
    write_file(doc, path, None, &Extras::default(), &mut |_, _| Ok(()))
}

/// Like [`save`], keeping the fields and files of a newer minor version that
/// [`open`] left in `extras`. Only with `extras` from that same file can a file of
/// a newer version be saved over.
pub fn save_with_extras(doc: &Document, path: &Path, extras: &Extras) -> Result<(), FileError> {
    write_file(doc, path, None, extras, &mut |_, _| Ok(()))
}

#[doc(hidden)]
pub fn save_with_fault(doc: &Document, path: &Path, fault: Option<Fault>) -> Result<(), FileError> {
    write_file(doc, path, fault, &Extras::default(), &mut |_, _| Ok(()))
}

/// `inject` is called before each step and may fail it (tests simulate a bad disk).
pub(crate) fn write_file(
    doc: &Document,
    path: &Path,
    fault: Option<Fault>,
    extras: &Extras,
    inject: &mut dyn FnMut(Stage, &Path) -> io::Result<()>,
) -> Result<(), FileError> {
    // Never overwrite a file from a newer version, unless we hold what it has that
    // we do not know. A damaged file may be replaced.
    let existing_ok = match read_manifest(path) {
        Ok(m) if m.format_version > FORMAT_VERSION && extras.format_version().is_none_or(|v| v < m.format_version) => {
            return Err(FileError::WouldOverwriteNewer(m.format_version));
        }
        Ok(_) => true,
        Err(_) => false,
    };

    let bytes = encode(doc, extras)?;
    let tmp = temp_path(path, "tmp");
    let mut stage = Stage::CreateTemp;
    let result = (|| -> io::Result<()> {
        inject(Stage::CreateTemp, path)?;
        let mut f = File::create(&tmp)?;
        stage = Stage::WriteTemp;
        inject(stage, path)?;
        if fault == Some(Fault::DuringTempWrite) {
            f.write_all(&bytes[..bytes.len() / 2])?;
            f.sync_all()?;
            return Err(stopped());
        }
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        if fault == Some(Fault::AfterTempWritten) {
            return Err(stopped());
        }
        // Keep the previous good version. Copy, then rename, so the .bak is never half written.
        if existing_ok {
            stage = Stage::Backup;
            inject(stage, path)?;
            let bak_tmp = temp_path(path, "bak");
            fs::copy(path, &bak_tmp)?;
            File::open(&bak_tmp)?.sync_all()?;
            fs::rename(&bak_tmp, backup_path(path))?;
        }
        if fault == Some(Fault::AfterBackup) {
            return Err(stopped());
        }
        // Atomic replace on Linux and macOS; on Windows std uses MoveFileEx with REPLACE_EXISTING.
        stage = Stage::Replace;
        inject(stage, path)?;
        fs::rename(&tmp, path)?;
        sync_dir(path);
        remove_stale_temp_files(path);
        Ok(())
    })();
    if result.is_err() && fault.is_none() {
        let _ = fs::remove_file(&tmp);
    }
    match result {
        Ok(()) => Ok(()),
        // Faults of the crash tests stay as they are.
        Err(e) if fault.is_some() => Err(FileError::Io(e)),
        Err(e) => Err(FileError::Save { kind: classify(stage, &e), source: e }),
    }
}

/// Remove temporary files left by a save that was killed part way.
fn remove_stale_temp_files(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return };
    let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
    let prefix = format!(".{}.", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if let Some(rest) = n.strip_prefix(&prefix)
            && (rest.starts_with("tmp-") || rest.starts_with("bak-"))
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn stopped() -> io::Error {
    io::Error::other("save stopped by test fault")
}

#[cfg(unix)]
fn sync_dir(path: &Path) {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
        && let Ok(d) = File::open(dir)
    {
        let _ = d.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_dir(_path: &Path) {}

fn encode(doc: &Document, extras: &Extras) -> Result<Vec<u8>, FileError> {
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), FileError> {
        zip.start_file(name, opts)?;
        zip.write_all(bytes)?;
        Ok(())
    };
    // Serialise, and put back the fields of a newer version that we kept for this file.
    let json = |value: &dyn erased::Json, unknown: Option<&serde_json::Value>| -> Result<Vec<u8>, FileError> {
        let Some(unknown) = unknown else { return Ok(value.to_json()?) };
        let mut v = value.to_value()?;
        extras::merge(&mut v, unknown);
        Ok(serde_json::to_vec_pretty(&v)?)
    };
    let manifest = match &extras.manifest {
        Some((old, unknown)) => {
            let ours = Manifest::for_doc(doc);
            let m = Manifest {
                format_version: old.format_version.max(FORMAT_VERSION),
                minimum_reader_version: old.minimum_reader_version.max(ours.minimum_reader_version),
                ..ours
            };
            json(&m, Some(unknown))?
        }
        None => json(&Manifest::for_doc(doc), None)?,
    };
    put("manifest.json", &manifest)?;
    let document = DocumentFile {
        meta: doc.meta.clone(),
        page: doc.page.clone(),
        blocks: doc.blocks.clone(),
        ids: doc.ids.clone(),
        styles: doc.styles.clone(),
        links: used_links(doc),
        names: doc.names.clone(),
        rules: doc.rules.clone(),
        filters: doc.filters.clone(),
        sources: doc.sources.clone(),
        unprinted: doc.unprinted.clone(),
        tab_order: doc.tab_order.clone(),
        tab_colors: doc.tab_colors.clone(),
        comments: doc.comments.clone(),
        review: doc.review.clone(),
        language: doc.language,
    };
    put("document.json", &json(&document, extras.fields.get("document.json"))?)?;
    for (id, table) in &doc.tables {
        let name = format!("tables/{}.json", id.0);
        put(&name, &json(table, extras.fields.get(&name))?)?;
    }
    for (id, chart) in &doc.charts {
        let name = format!("charts/{}.json", id.0);
        put(&name, &json(chart, extras.fields.get(&name))?)?;
    }
    for name in used_media(doc) {
        if let Some(m) = doc.media.get(&name) {
            put(&format!("media/{name}"), &m.0)?;
        }
    }
    for (name, bytes) in &extras.files {
        put(name, bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Lets one closure write values of different types.
mod erased {
    pub trait Json {
        fn to_json(&self) -> Result<Vec<u8>, serde_json::Error>;
        fn to_value(&self) -> Result<serde_json::Value, serde_json::Error>;
    }
    impl<T: serde::Serialize> Json for T {
        fn to_json(&self) -> Result<Vec<u8>, serde_json::Error> {
            serde_json::to_vec_pretty(self)
        }
        fn to_value(&self) -> Result<serde_json::Value, serde_json::Error> {
            serde_json::to_value(self)
        }
    }
}

/// Open `path`. If it is damaged and a readable `.bak` exists, open that instead.
pub fn open(path: &Path) -> Result<Opened, FileError> {
    match open_exact(path) {
        Ok(o) => Ok(o),
        Err(FileError::Corrupt(why)) => {
            let bak = backup_path(path);
            match open_exact(&bak) {
                Ok(mut o) => {
                    o.recovered_from_backup = true;
                    Ok(o)
                }
                Err(_) => Err(FileError::Corrupt(why)),
            }
        }
        Err(e) => Err(e),
    }
}

/// Open exactly this file, with no fallback.
pub fn open_exact(path: &Path) -> Result<Opened, FileError> {
    open_reader(File::open(path)?)
}

/// The most one file inside the zip may unpack to, so a damaged or hostile file
/// cannot use all memory.
const MAX_ENTRY_BYTES: u64 = 1 << 30;

fn is_known(name: &str) -> bool {
    name == "manifest.json"
        || name == "document.json"
        || (name.starts_with("tables/") && name.ends_with(".json"))
        || (name.starts_with("charts/") && name.ends_with(".json"))
}

/// Open a `.ldg` from any seekable source (the fuzz target uses a byte buffer).
/// Never panics on bad input: every problem is a [`FileError`].
pub fn open_reader<R: Read + io::Seek>(source: R) -> Result<Opened, FileError> {
    let mut zip = zip::ZipArchive::new(source)?;
    let mut files: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut unknown_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut media = BTreeMap::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let name = entry.name()?.to_string();
        if name.ends_with('/') {
            continue;
        }
        let mut buf = Vec::new();
        entry.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut buf)?;
        if buf.len() as u64 > MAX_ENTRY_BYTES {
            return Err(FileError::Corrupt(format!("{name} is too large")));
        }
        if is_known(&name) {
            files.insert(name, serde_json::from_slice(&buf)?);
        } else if let Some(m) = name.strip_prefix("media/").filter(|m| !m.is_empty() && !m.contains('/')) {
            media.insert(m.to_string(), ledger_model::Media::new(buf));
        } else {
            unknown_files.insert(name, buf);
        }
    }
    let manifest_value = files.remove("manifest.json").ok_or_else(|| FileError::Corrupt("no manifest.json".into()))?;
    let manifest: Manifest = serde_json::from_value(manifest_value.clone())?;
    if manifest.minimum_reader_version > FORMAT_VERSION {
        return Err(FileError::NeedsNewerApp(manifest.minimum_reader_version));
    }
    if manifest.format_version < OLDEST_READABLE {
        return Err(FileError::TooOld(manifest.format_version));
    }
    let from_newer = manifest.format_version > FORMAT_VERSION;
    // For a newer file, keep what it has that we do not know.
    let mut extras = Extras::default();
    let originals = from_newer.then(|| files.clone());
    if from_newer {
        let unknown = extras::unknown(&manifest_value, &serde_json::to_value(&manifest)?).unwrap_or_default();
        extras.manifest = Some((manifest.clone(), unknown));
        extras.files = unknown_files;
    }
    migrate(&mut files, manifest.format_version)?;

    let doc_file: DocumentFile = serde_json::from_value(
        files.remove("document.json").ok_or_else(|| FileError::Corrupt("no document.json".into()))?,
    )?;
    let mut keep = |name: &str, known: &dyn Fn() -> Result<serde_json::Value, serde_json::Error>| -> Result<(), FileError> {
        if let Some(original) = originals.as_ref().and_then(|o| o.get(name))
            && let Some(u) = extras::unknown(original, &known()?)
        {
            extras.fields.insert(name.to_string(), u);
        }
        Ok(())
    };
    keep("document.json", &|| serde_json::to_value(&doc_file))?;
    let mut doc = Document {
        meta: doc_file.meta,
        page: doc_file.page,
        blocks: doc_file.blocks,
        ids: doc_file.ids,
        styles: doc_file.styles,
        links: doc_file.links,
        names: doc_file.names,
        rules: doc_file.rules,
        filters: doc_file.filters,
        sources: doc_file.sources,
        unprinted: doc_file.unprinted,
        tab_order: doc_file.tab_order,
        tab_colors: doc_file.tab_colors,
        comments: doc_file.comments,
        review: doc_file.review,
        language: doc_file.language,
        media,
        ..Default::default()
    };
    for (name, value) in files {
        if name.starts_with("tables/") {
            let t: Table = serde_json::from_value(value)?;
            keep(&name, &|| serde_json::to_value(&t))?;
            doc.tables.insert(t.id, t);
        } else if name.starts_with("charts/") {
            let c: ChartSpec = serde_json::from_value(value)?;
            keep(&name, &|| serde_json::to_value(&c))?;
            doc.charts.insert(c.id, c);
        }
    }
    if manifest.format_version < 2 {
        // Format 1 kept formulas as A1 text; they are stored by id from format 2.
        ledger_model::formula::convert_document_a1(&mut doc);
    }
    Ok(Opened { doc, from_newer, extras, recovered_from_backup: false, manifest })
}

/// One step per format version: `MIGRATIONS[i]` upgrades format `i + 1` to `i + 2`.
/// Every step gets a fixture file in `tests/fixtures/` when it is added.
type Migration = fn(&mut BTreeMap<String, serde_json::Value>) -> Result<(), FileError>;
const MIGRATIONS: &[Migration] = &[];

fn migrate(files: &mut BTreeMap<String, serde_json::Value>, from: u32) -> Result<(), FileError> {
    let start = (from.saturating_sub(1)) as usize;
    for step in MIGRATIONS.iter().skip(start) {
        step(files)?;
    }
    Ok(())
}

/// Read only the manifest, for the newer-file check.
pub fn read_manifest(path: &Path) -> Result<Manifest, FileError> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    let mut entry = zip.by_name("manifest.json")?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    Ok(serde_json::from_slice(&buf)?)
}
fn is_default_language(l: &ledger_model::Language) -> bool {
    *l == ledger_model::Language::default()
}

