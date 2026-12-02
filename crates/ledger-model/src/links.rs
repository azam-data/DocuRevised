//! Hyperlinks (P9-S11). A run's `TextStyle::link` names one of the document's
//! links by number, so `TextStyle` stays `Copy`; the targets live in
//! `Document::links`, changed with `Command::SetLink`.

use serde::{Deserialize, Serialize};

use crate::{BlockId, DocPos, DocRange, Document, Run};

/// Where a link goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// A web or mail address: `https://…`, `mailto:…`.
    Web(String),
    /// A file on this computer or the network, as typed: `C:\Reports\May.pdf`.
    File(String),
    /// A heading (or caption) in this document.
    Heading(BlockId),
}

impl Link {
    /// What the user typed in the address box. Web addresses without a scheme
    /// get `https://`, mail addresses `mailto:`; anything else is a file.
    pub fn parse(s: &str) -> Option<Link> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        let lower = s.to_ascii_lowercase();
        if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
            return Some(Link::Web(s.into()));
        }
        if lower.starts_with("www.") {
            return Some(Link::Web(format!("https://{s}")));
        }
        if s.contains('@') && !s.contains(['/', '\\', ' ']) {
            return Some(Link::Web(format!("mailto:{s}")));
        }
        let path = s.strip_prefix("file://").unwrap_or(s);
        // `file:///C:/x` is the Windows path `C:/x`.
        let b = path.as_bytes();
        let path = if b.len() > 2 && b[0] == b'/' && b[2] == b':' { &path[1..] } else { path };
        Some(Link::File(path.to_string()))
    }

    /// The address for a PDF or Word file; `None` for a heading.
    pub fn url(&self) -> Option<String> {
        match self {
            Link::Web(u) => Some(u.clone()),
            Link::File(p) => Some(file_url(p)),
            Link::Heading(_) => None,
        }
    }

    /// What the address box shows.
    pub fn address(&self) -> String {
        match self {
            Link::Web(u) => u.clone(),
            Link::File(p) => p.clone(),
            Link::Heading(_) => String::new(),
        }
    }
}

/// `C:\a b\x.pdf` -> `file:///C:/a%20b/x.pdf`; `\\server\share` -> `file://server/share`.
fn file_url(p: &str) -> String {
    let p = p.replace('\\', "/").replace(' ', "%20");
    if let Some(unc) = p.strip_prefix("//") {
        format!("file://{unc}")
    } else if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

/// A number for a new link: one more than the highest in use.
pub fn next_id(doc: &Document) -> u32 {
    doc.links.keys().next_back().map_or(1, |k| k + 1)
}

/// The target of link `id`, if the document has it.
pub fn target(doc: &Document, id: Option<u32>) -> Option<&Link> {
    doc.links.get(&id?)
}

/// The whole link at `pos` (inside it or at either end) and its number.
pub fn link_span(doc: &Document, pos: DocPos) -> Option<(DocRange, u32)> {
    let b = doc.blocks.get(doc.block_index(pos.block)?)?;
    let para = crate::range::para_of(&b.kind)?;
    let mut spans = Vec::new();
    let mut at = 0;
    for r in &para.runs {
        let (n, link) = match r {
            Run::Text { text, style } => (text.chars().count(), style.link),
            _ => (1, None),
        };
        spans.push((at, at + n, link));
        at += n;
    }
    let off = pos.offset;
    let i = spans
        .iter()
        .position(|&(a, z, l)| l.is_some() && a < off && off < z)
        .or_else(|| spans.iter().position(|&(a, z, l)| l.is_some() && a < off && off == z))
        .or_else(|| spans.iter().position(|&(a, z, l)| l.is_some() && a == off && a < z))?;
    let id = spans[i].2?;
    let (mut lo, mut hi) = (i, i);
    while lo > 0 && spans[lo - 1].2 == Some(id) {
        lo -= 1;
    }
    while hi + 1 < spans.len() && spans[hi + 1].2 == Some(id) {
        hi += 1;
    }
    Some((DocRange::new(DocPos::new(pos.block, spans[lo].0), DocPos::new(pos.block, spans[hi].1)), id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_as_typed() {
        assert_eq!(Link::parse("www.example.com"), Some(Link::Web("https://www.example.com".into())));
        assert_eq!(Link::parse("cfo@example.com"), Some(Link::Web("mailto:cfo@example.com".into())));
        assert_eq!(Link::parse(" "), None);
        let f = Link::parse(r"C:\Board packs\May.pdf").unwrap();
        assert_eq!(f.url().unwrap(), "file:///C:/Board%20packs/May.pdf");
        assert_eq!(Link::parse(r"\\fs1\finance").unwrap().url().unwrap(), "file://fs1/finance");
        assert_eq!(Link::parse("file:///tmp/a.pdf").unwrap(), Link::File("/tmp/a.pdf".into()));
        assert_eq!(Link::parse("file:///C:/a.pdf").unwrap(), Link::File("C:/a.pdf".into()));
    }
}
