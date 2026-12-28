use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::captions::CaptionKind;
use crate::chart::ChartSpec;
use crate::ids::{BlockId, ChartId, ColId, IdGen, RowId, TableId};
use crate::lists::ListItem;
use crate::media::{ImageSpec, Media};
use crate::styles::{CharStyleName, StyleSheet};
use crate::table::Table;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Meta {
    pub title: String,
    /// The date the report is as at, `YYYY-MM-DD` (P9-S6): the `{date}` field
    /// of headers and footers; roll forward (P9-S7) moves it on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_date: Option<String>,
    /// Display unit of every table that has none of its own (P9-S8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_unit: Option<crate::DisplayUnit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub top_mm: f32,
    pub right_mm: f32,
    pub bottom_mm: f32,
    pub left_mm: f32,
}

/// Running header and footer text (P4-S3).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HeaderFooter {
    /// Text at the top of each page, left aligned. Empty: no header.
    #[serde(default)]
    pub header: String,
    /// Text at the foot of each page, left aligned.
    #[serde(default)]
    pub footer: String,
    /// "Page x of y" at the right of the footer.
    #[serde(default)]
    pub page_numbers: bool,
    /// The first page shows no header.
    #[serde(default)]
    pub first_page_different: bool,
    /// Centre and right parts of the header and footer (P9-S6). All parts may
    /// hold the fields `{title}`, `{date}`, `{page}` and `{pages}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub header_center: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub header_right: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub footer_center: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub footer_right: String,
    /// A picture (its media name) at the left of the header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// How page numbers are written.
    #[serde(default, skip_serializing_if = "PageNumbers::is_arabic")]
    pub numbers: PageNumbers,
}

/// How page numbers are written (P9-S6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageNumbers {
    #[default]
    Arabic,
    LowerRoman,
    UpperRoman,
}

impl PageNumbers {
    pub const ALL: [PageNumbers; 3] = [PageNumbers::Arabic, PageNumbers::LowerRoman, PageNumbers::UpperRoman];

    fn is_arabic(&self) -> bool {
        *self == PageNumbers::Arabic
    }

    /// The Typst numbering pattern.
    pub fn pattern(self) -> &'static str {
        match self {
            PageNumbers::Arabic => "1",
            PageNumbers::LowerRoman => "i",
            PageNumbers::UpperRoman => "I",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            PageNumbers::Arabic => "1, 2, 3",
            PageNumbers::LowerRoman => "i, ii, iii",
            PageNumbers::UpperRoman => "I, II, III",
        }
    }
}

impl HeaderFooter {
    /// Whether anything beyond the P4-S3 header and footer is used.
    pub fn is_rich(&self) -> bool {
        let fields = |s: &str| s.contains('{');
        !self.header_center.is_empty()
            || !self.header_right.is_empty()
            || !self.footer_center.is_empty()
            || !self.footer_right.is_empty()
            || self.logo.is_some()
            || self.numbers != PageNumbers::Arabic
            || fields(&self.header)
            || fields(&self.footer)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageSetup {
    pub paper: Paper,
    pub landscape: bool,
    pub margins: Margins,
    #[serde(default)]
    pub running: HeaderFooter,
    /// Text across every page, such as DRAFT or Confidential (P9-S6).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub watermark: String,
}

impl Default for PageSetup {
    fn default() -> Self {
        let m = 20.0;
        Self {
            paper: Paper::A4,
            landscape: false,
            margins: Margins { top_mm: m, right_mm: m, bottom_mm: m, left_mm: m },
            running: HeaderFooter::default(),
            watermark: String::new(),
        }
    }
}

impl Paper {
    /// Width and height in millimetres, portrait.
    pub fn size_mm(self) -> (f32, f32) {
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        }
    }
}

impl PageSetup {
    /// Smallest text width or height the page setup dialog allows.
    pub const MIN_TEXT_MM: f32 = 50.0;

    /// Page width and height in millimetres, with orientation applied.
    pub fn page_size_mm(&self) -> (f32, f32) {
        let (w, h) = self.paper.size_mm();
        if self.landscape { (h, w) } else { (w, h) }
    }

    /// Width of the text area between the left and right margins.
    pub fn text_width_mm(&self) -> f32 {
        self.page_size_mm().0 - self.margins.left_mm - self.margins.right_mm
    }

    /// Height of the text area between the top and bottom margins.
    pub fn text_height_mm(&self) -> f32 {
        self.page_size_mm().1 - self.margins.top_mm - self.margins.bottom_mm
    }

    /// Margins are not negative and leave at least [`Self::MIN_TEXT_MM`] each way.
    pub fn is_valid(&self) -> bool {
        let m = self.margins;
        [m.top_mm, m.right_mm, m.bottom_mm, m.left_mm].iter().all(|v| v.is_finite() && *v >= 0.0)
            && self.text_width_mm() >= Self::MIN_TEXT_MM
            && self.text_height_mm() >= Self::MIN_TEXT_MM
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    /// A named character style (P9-S1); its look comes from the style sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_style: Option<CharStyleName>,
    /// Direct formatting on top of the style (P9-S10). `None` and false keep
    /// what the paragraph style says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<crate::FontFamily>,
    /// Size in half points (Word's unit): 21 is 10.5 pt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half_pt: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<crate::Rgb>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    /// A hyperlink (P9-S11): a key of `Document::links`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
    /// A review comment (P18-S1): a key of `Document::comments`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<u32>,
    /// Only in a marked-up document (`review::markup`), never saved.
    #[serde(skip)]
    pub markup: Option<crate::review::Markup>,
}

/// Superscript or subscript (P9-S10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Script {
    Super,
    Sub,
}

impl TextStyle {
    /// Only the bold, italic, underline and character style: what Clear
    /// formatting keeps is none of it, so this is for comparisons.
    pub fn is_direct(&self) -> bool {
        self.font.is_some() || self.half_pt.is_some() || self.color.is_some() || self.highlight.is_some() || self.strike || self.script.is_some()
    }
}

/// Direct paragraph formatting on top of the paragraph style (P9-S10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParaFormat {
    /// Line spacing in percent of single (115, 150, 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_pct: Option<u16>,
    /// Space before and after, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_pt: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_pt: Option<u16>,
    /// Left indent and first-line indent, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent_mm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_mm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<crate::Rgb>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub border: bool,
}

impl ParaFormat {
    pub fn is_default(&self) -> bool {
        *self == ParaFormat::default()
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Run {
    Text {
        text: String,
        #[serde(default, flatten)]
        style: TextStyle,
    },
    /// A live value from a table cell, shown with that cell's format (P3-S4).
    Field { table: TableId, row: RowId, col: ColId },
    /// A cross-reference (P9-S4) to a heading or caption: its label or text,
    /// or with `page` the page it is on. Counts as one character, like a field.
    Ref {
        block: BlockId,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        page: bool,
    },
    /// A footnote (P9-S5): its number in the text, its words at the page foot.
    /// Counts as one character.
    Note { text: String },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Paragraph {
    pub runs: Vec<Run>,
    #[serde(default)]
    pub align: Alignment,
    /// The paragraph style's name (P9-S1); `None` is Normal. Headings take
    /// "Heading N" from their level and ignore this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// A bulleted or numbered list item (P9-S2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<ListItem>,
    /// A numbered caption (P9-S4): "Table n: " or "Figure n: " before the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<CaptionKind>,
    /// A template's prompt (P9-S9), shown greyed while the paragraph is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Direct paragraph formatting (P9-S10).
    #[serde(default, skip_serializing_if = "ParaFormat::is_default")]
    pub format: ParaFormat,
}

impl Paragraph {
    /// The prompt to show: the placeholder while there is no text.
    pub fn prompt(&self) -> Option<&str> {
        let empty = self.runs.iter().all(|r| matches!(r, Run::Text { text, .. } if text.is_empty()));
        self.placeholder.as_deref().filter(|_| empty)
    }
}

impl Paragraph {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            runs: vec![Run::Text { text: text.into(), style: TextStyle::default() }],
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    Paragraph { para: Paragraph },
    Heading { level: u8, para: Paragraph },
    Table { table: TableId },
    Chart { chart: ChartId },
    /// Two charts or pictures side by side, each in half the text width (P5-S2;
    /// pictures P9-S3). An empty side is left blank.
    Columns { left: Option<ColumnItem>, right: Option<ColumnItem> },
    PageBreak,
    /// A picture (P9-S3).
    Image { image: ImageSpec },
    /// A table of contents, or a list of tables or figures (P9-S5).
    Contents { contents: crate::contents::ContentsKind },
    /// A section break (P9-S6): the pages after it have their own setup
    /// (orientation, margins, header and footer), and may number from `restart_at`.
    SectionBreak {
        page: Box<PageSetup>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        restart_at: Option<u32>,
    },
    /// A rectangle, rounded box, line, arrow or callout (P9-S11).
    Shape { shape: crate::ShapeSpec },
}

/// One side of a two-column row: a chart (a bare chart id in the file, as
/// before P9-S3) or a picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColumnItem {
    Chart(ChartId),
    Image(ImageSpec),
}

impl ColumnItem {
    pub fn chart(&self) -> Option<ChartId> {
        match self {
            ColumnItem::Chart(c) => Some(*c),
            ColumnItem::Image(_) => None,
        }
    }

    pub fn image(&self) -> Option<&ImageSpec> {
        match self {
            ColumnItem::Image(i) => Some(i),
            ColumnItem::Chart(_) => None,
        }
    }
}

impl From<ChartId> for ColumnItem {
    fn from(c: ChartId) -> Self {
        ColumnItem::Chart(c)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: BlockId,
    #[serde(flatten)]
    pub kind: BlockKind,
}

/// A document's spell check language (P16-S2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en-GB")]
    EnglishUk,
    #[serde(rename = "en-US")]
    EnglishUs,
    #[serde(rename = "none")]
    Off,
}

impl Language {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    pub meta: Meta,
    pub page: PageSetup,
    pub blocks: Vec<Block>,
    pub tables: BTreeMap<TableId, Table>,
    pub charts: BTreeMap<ChartId, ChartSpec>,
    pub ids: IdGen,
    /// Paragraph and character styles (P9-S1).
    #[serde(default, skip_serializing_if = "StyleSheet::is_default")]
    pub styles: StyleSheet,
    /// Picture files by name (P9-S3). Stored as `media/<name>` in the file,
    /// never inside `document.json`.
    #[serde(skip)]
    pub media: BTreeMap<String, Media>,
    /// Hyperlink targets by number (P9-S11), named by `TextStyle::link`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<u32, crate::Link>,
    /// Named ranges (P11-S6): the name as typed to the stored reference it
    /// stands for, `[t3!r1c2:r4c2]`, always with its table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// Conditional formatting (P11-S7); a later rule wins over an earlier one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::Rule>,
    /// Row filters (P11-S8), by table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub filters: BTreeMap<crate::TableId, crate::TableFilter>,
    /// Where a table's numbers come from (P12-S3).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<crate::TableId, crate::SourceLink>,
    /// Tables left off the page and out of print (P11-S9).
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub unprinted: std::collections::BTreeSet<crate::TableId>,
    /// The data view's tab order and tab colours (P11-S10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tab_order: Vec<crate::TableId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tab_colors: BTreeMap<crate::TableId, crate::Rgb>,
    /// Review comments (P18-S1) by number, named by `TextStyle::comment` or a cell.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub comments: BTreeMap<u32, crate::comments::Comment>,
    /// Tracked changes (P18-S2); `None` when tracking is off and nothing waits for an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Box<crate::review::Review>>,
    /// The language spell check reads the text in (P16-S2).
    #[serde(default, skip_serializing_if = "Language::is_default")]
    pub language: Language,
    /// Who and when for the marks of a marked-up document; never saved.
    #[serde(skip)]
    pub markup: Vec<(String, String)>,
}

impl Document {
    pub fn new(title: impl Into<String>) -> Self {
        Self { meta: Meta { title: title.into(), report_date: None, display_unit: None }, ..Default::default() }
    }

    pub fn block_index(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|b| b.id == id)
    }

    pub fn table_by_name(&self, name: &str) -> Option<&Table> {
        self.tables.values().find(|t| t.name.eq_ignore_ascii_case(name))
    }
}
