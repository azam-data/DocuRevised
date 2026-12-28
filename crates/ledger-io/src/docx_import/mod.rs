//! Word import (P12-S1): a `.docx` file becomes a new Ledger document. What
//! Ledger cannot hold becomes the nearest allowed form (D6) and is listed in
//! the import report. `body.rs` reads paragraphs, `table.rs` tables,
//! `page.rs` sections, headers and footers, `styles.rs` styles and lists,
//! `chart.rs` embedded charts.

mod body;
mod chart;
mod page;
mod styles;
mod table;
mod xml;

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek};
use std::path::Path;

use ledger_model::{Document, ImageFormat, Media, media_name};

use crate::FileError;

/// The new document, and one sentence for each kind of thing that changed or was left out.
#[derive(Debug)]
pub struct Imported {
    pub doc: Document,
    pub report: Vec<String>,
}

/// A part larger than this is not read (a damaged or hostile file).
const MAX_PART: u64 = 100 * 1024 * 1024;

#[derive(Default)]
struct Report(BTreeMap<&'static str, usize>);

impl Report {
    fn add(&mut self, what: &'static str) {
        *self.0.entry(what).or_default() += 1;
    }

    fn lines(&self) -> Vec<String> {
        self.0.iter().map(|(what, n)| if *n == 1 { what.to_string() } else { format!("{what} ({n} times)") }).collect()
    }
}

/// One relationship: where it points, and whether that is outside the file.
#[derive(Clone)]
struct Rel {
    target: String,
    external: bool,
}

struct Package<R: Read + Seek> {
    zip: zip::ZipArchive<R>,
}

impl<R: Read + Seek> Package<R> {
    fn bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        let f = self.zip.by_name(name).ok()?;
        let mut out = vec![];
        f.take(MAX_PART).read_to_end(&mut out).ok()?;
        Some(out)
    }

    fn text(&mut self, name: &str) -> Option<String> {
        String::from_utf8(self.bytes(name)?).ok()
    }

    /// The relationships of part `word/<name>`.
    fn rels(&mut self, name: &str) -> HashMap<String, Rel> {
        let Some(text) = self.text(&format!("word/_rels/{name}.rels")) else { return HashMap::new() };
        let Ok(x) = roxmltree::Document::parse(&text) else { return HashMap::new() };
        x.root_element()
            .children()
            .filter_map(|r| {
                let target = xml::attr(r, "Target")?.to_string();
                let external = xml::attr(r, "TargetMode") == Some("External");
                Some((xml::attr(r, "Id")?.to_string(), Rel { target, external }))
            })
            .collect()
    }

    /// The text of the part a relationship of the main document points to.
    fn part(&mut self, rel: &Rel) -> Option<String> {
        if rel.external {
            return None;
        }
        match rel.target.strip_prefix('/') {
            Some(p) => self.text(p),
            None => self.text(&format!("word/{}", rel.target)),
        }
    }

    /// The picture a relationship points to, stored into `doc`.
    fn picture(&mut self, rel: &Rel, doc: &mut Document) -> Option<String> {
        if rel.external {
            return None;
        }
        let path = match rel.target.strip_prefix('/') {
            Some(p) => p.to_string(),
            None => format!("word/{}", rel.target),
        };
        let bytes = self.bytes(&path)?;
        let format = ImageFormat::sniff(&bytes)?;
        let name = media_name(&bytes, format);
        doc.media.insert(name.clone(), Media::new(bytes));
        Some(name)
    }
}

pub fn import(path: &Path) -> Result<Imported, FileError> {
    let file = std::fs::File::open(path)?;
    let title = path.file_stem().map_or_else(|| "Imported".into(), |s| s.to_string_lossy().into_owned());
    read(std::io::BufReader::new(file), &title)
}

/// Read a `.docx`; `title` is used when the file has none of its own.
pub fn read<R: Read + Seek>(reader: R, title: &str) -> Result<Imported, FileError> {
    let bad = |m: &str| FileError::Corrupt(format!("not a Word document: {m}"));
    let zip = zip::ZipArchive::new(reader).map_err(|_| bad("it is not a .docx file"))?;
    let mut pkg = Package { zip };
    let main = pkg.text("word/document.xml").ok_or_else(|| bad("it has no document part"))?;
    let main = roxmltree::Document::parse(&main).map_err(|e| bad(&e.to_string()))?;
    let core_title = pkg.text("docProps/core.xml").and_then(|t| {
        let x = roxmltree::Document::parse(&t).ok()?;
        let title = xml::all(x.root_element(), "title").next()?.text()?.trim().to_string();
        (!title.is_empty()).then_some(title)
    });
    let doc = Document::new(core_title.unwrap_or_else(|| title.to_string()));
    body::read_body(&mut pkg, main.root_element(), doc)
}
