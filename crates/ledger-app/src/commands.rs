//! The command registry (P8-S9): every command once, with its name, icon,
//! tab and group, shortcut and enabled-state check. The ribbon, the Quick
//! Access Toolbar and (from P8-S10) command search all read it.

use crate::app::{ALIGNMENTS, Action, BLOCK_TYPES, LedgerApp};
use crate::chart_dialog::ChartAction;
use crate::chart_edit::Side;
use crate::session::Caret;
use ledger_model::direct::Case;
use ledger_model::{BlockKind, ContentsKind, DisplayUnit, ShapeKind};
use crate::format_ui::Direct as D;

/// Ribbon tabs, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    File,
    #[default]
    Home,
    Insert,
    Layout,
    References,
    Review,
    View,
    /// Contextual: shown while a table is the selection.
    TableDesign,
    TableLayout,
    /// Contextual: shown while a chart is the selection.
    ChartDesign,
    ChartFormat,
    /// Contextual: shown while a picture is the selection (P9-S3).
    PictureFormat,
}

impl Tab {
    pub const ALL: [Tab; 7] = [Tab::File, Tab::Home, Tab::Insert, Tab::Layout, Tab::References, Tab::Review, Tab::View];

    /// The permanent tabs plus the contextual ones the selection calls for.
    pub fn shown(state: &State) -> Vec<Tab> {
        let mut v = Tab::ALL.to_vec();
        if state.on_table || state.in_grid {
            v.extend([Tab::TableDesign, Tab::TableLayout]);
        }
        if state.on_chart || state.on_columns {
            v.extend([Tab::ChartDesign, Tab::ChartFormat]);
        }
        if state.on_image {
            v.push(Tab::PictureFormat);
        }
        v
    }

    pub fn contextual(self) -> bool {
        !Tab::ALL.contains(&self)
    }

    /// The key that follows Alt for this tab.
    pub fn key_tip(self) -> char {
        match self {
            Tab::File => 'F',
            Tab::Home => 'H',
            Tab::Insert => 'N',
            Tab::Layout => 'P',
            Tab::References => 'S',
            Tab::Review => 'R',
            Tab::View => 'W',
            Tab::TableDesign => 'D',
            Tab::TableLayout => 'L',
            Tab::ChartDesign => 'C',
            Tab::ChartFormat => 'O',
            Tab::PictureFormat => 'J',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::File => "File",
            Tab::Home => "Home",
            Tab::Insert => "Insert",
            Tab::Layout => "Layout",
            Tab::References => "References",
            Tab::Review => "Review",
            Tab::View => "View",
            Tab::TableDesign => "Table Design",
            Tab::TableLayout => "Table Layout",
            Tab::ChartDesign => "Chart Design",
            Tab::ChartFormat => "Chart Format",
            Tab::PictureFormat => "Picture Format",
        }
    }
}

/// One registered command.
#[derive(Debug, Clone, Copy)]
pub struct Cmd {
    pub action: Action,
    /// Shown on the button and used as its accessible name.
    pub name: &'static str,
    /// Short symbol: the whole button when the ribbon is narrow.
    pub icon: &'static str,
    pub tab: Tab,
    pub group: &'static str,
}

const fn cmd(action: Action, name: &'static str, icon: &'static str, tab: Tab, group: &'static str) -> Cmd {
    Cmd { action, name, icon, tab, group }
}

/// What decides whether a command is available.
#[derive(Debug, Clone, Copy, Default)]
pub struct State {
    pub writable: bool,
    pub in_text: bool,
    pub on_block: bool,
    pub in_grid: bool,
    pub on_table: bool,
    pub can_field: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub on_chart: bool,
    pub on_columns: bool,
    pub on_image: bool,
    pub on_shape: bool,
}

impl LedgerApp {
    pub fn ribbon_keytips(&self) -> crate::ribbon::KeyTips {
        self.ribbon.keytips
    }

    pub fn ribbon_search(&self) -> &str {
        &self.ribbon.search
    }

    pub fn start_key_tips(&mut self) {
        self.ribbon.keytips = crate::ribbon::KeyTips::Tabs;
    }

    pub fn ribbon_tab(&self) -> Tab {
        self.ribbon.tab
    }

    pub fn command_state(&self) -> State {
        let writable = !self.session.is_read_only();
        let on_page = writable && self.can_format();
        let on_block = writable && self.editor.current.is_some();
        let block = self.editor.current.map(|c| c.block());
        let kind = block.and_then(|b| self.session.doc.block_index(b)).map(|i| &self.session.doc.blocks[i].kind);
        State {
            writable,
            in_text: on_page || (on_block && matches!(self.editor.current, Some(Caret::Text { .. }))),
            on_block,
            in_grid: writable && self.editor.grid.is_some(),
            on_table: writable && block.and_then(|b| self.session.table_of_block(b)).is_some(),
            can_field: writable && self.editor.grid.is_some() && (self.editor.last_text.is_some() || on_page),
            can_undo: self.session.can_undo(),
            can_redo: self.session.can_redo(),
            on_chart: writable && matches!(kind, Some(BlockKind::Chart { .. })),
            on_columns: writable && matches!(kind, Some(BlockKind::Columns { .. })),
            on_image: writable && matches!(kind, Some(BlockKind::Image { .. })),
            on_shape: writable && matches!(kind, Some(BlockKind::Shape { .. })),
        }
    }
}

impl State {
    pub fn enabled(&self, action: Action) -> bool {
        use Action::*;
        match action {
            New | Open | OpenSample | Save | SaveAs | ExportPdf | ExportXlsx | ExportDocx | ExportText | ExportMarkdown | OpenRecent(_)
            | Quit | ZoomIn | ZoomOut | ZoomReset | ShowFormulas => true,
            ImportXlsx | PageSetup | InsertTable | ParagraphBelow => self.writable,
            Undo => self.can_undo,
            Redo => self.can_redo,
            Bold | Italic | Underline | Paragraph | Heading1 | Heading2 | Heading3 | AlignLeft | AlignCenter
            | AlignRight | Justify => self.in_text,
            PageBreak | MoveBlockUp | MoveBlockDown | DeleteBlock => self.on_block,
            InsertField => self.can_field,
            TableProperties | TableStyle => self.on_table,
            NumberFormat | Table(_) => self.in_grid,
            Chart(ChartAction::Insert) => self.in_grid && self.writable,
            Chart(ChartAction::Properties(Side::Only)) | Chart(ChartAction::SideBySide) => self.on_chart,
            Chart(ChartAction::Properties(_)) | Chart(ChartAction::Split) => self.on_columns,
            More(m) => m.enabled(self),
        }
    }
}

/// Every command, in display order within its tab and group.
pub fn all() -> Vec<Cmd> {
    use Action::*;
    use Tab::*;
    use crate::more_actions::More as M;
    use crate::comments_ui::CommentCmd as Co;
    use crate::appearance::LookCmd as L;
    use crate::spell_ui::SpellCmd as Sp;
    use crate::update_ui::HelpCmd as H;
    use ledger_model::Language;
    use crate::review_ui::{ReviewCmd as Rv, ReviewView as V};
    use crate::cells_ui::CellCmd as C;
    use crate::cell_format::{EdgeSet as E, NumStep as N};
    let mut v = vec![
        cmd(New, "New", "+", File, "Document"),
        cmd(Open, "Open…", "Op", File, "Document"),
        cmd(OpenSample, "Open sample document", "Ex", File, "Document"),
        cmd(Save, "Save", "Sv", File, "Save"),
        cmd(SaveAs, "Save As…", "Sv", File, "Save"),
        cmd(ExportPdf, "Export PDF…", "PDF", File, "Export"),
        cmd(More(M::PdfOptions), "Export PDF with options…", "PDF", File, "Export"),
        cmd(ExportXlsx, "Export Excel…", "XLS", File, "Export"),
        cmd(ExportDocx, "Export Word…", "DOC", File, "Export"),
        cmd(ExportText, "Export text…", "TXT", File, "Export"),
        cmd(ExportMarkdown, "Export Markdown…", "MD", File, "Export"),
        cmd(More(M::ExportLatex), "Export LaTeX…", "TeX", File, "Export"),
        cmd(ImportXlsx, "Import Excel sheets…", "Im", File, "Import"),
        cmd(More(M::ImportDocx), "Import Word document…", "Wd", File, "Import"),
        cmd(More(M::ImportHtml), "Import HTML template…", "Htm", File, "Import"),
        cmd(More(M::NewPeriod), "New period from this file…", "Nx", File, "Document"),
        cmd(More(M::NewFromTemplate), "New from template…", "Tpl", File, "Document"),
        cmd(More(M::SaveTemplate), "Save as template…", "Tpl", File, "Save"),
        cmd(More(M::FindReplace), "Find and replace…", "Fnd", Home, "Editing"),
        cmd(More(M::FontDialog), "Font…", "Aa", Home, "Font"),
        cmd(More(M::Direct(D::Grow)), "Grow font", "A+", Home, "Font"),
        cmd(More(M::Direct(D::Shrink)), "Shrink font", "A-", Home, "Font"),
        cmd(More(M::Direct(D::Strike)), "Strikethrough", "S", Home, "Font"),
        cmd(More(M::Direct(D::Superscript)), "Superscript", "x^2", Home, "Font"),
        cmd(More(M::Direct(D::Subscript)), "Subscript", "x_2", Home, "Font"),
        cmd(More(M::Direct(D::Highlight)), "Highlight", "Hl", Home, "Font"),
        cmd(More(M::Direct(D::Case(Case::Upper))), "UPPER CASE", "AB", Home, "Font"),
        cmd(More(M::Direct(D::Case(Case::Lower))), "lower case", "ab", Home, "Font"),
        cmd(More(M::Direct(D::Case(Case::Title))), "Title Case", "Ab", Home, "Font"),
        cmd(More(M::Direct(D::Clear)), "Clear formatting", "Clr", Home, "Font"),
        cmd(More(M::Direct(D::CopyFormat)), "Copy format", "Cp", Home, "Clipboard"),
        cmd(More(M::Direct(D::PasteFormat)), "Paste format", "Pf", Home, "Clipboard"),
        cmd(More(M::ParaDialog), "Paragraph…", "¶…", Home, "Paragraph"),
        cmd(More(M::Direct(D::Spacing(100))), "Line spacing 1.0", "1.0", Layout, "Paragraph"),
        cmd(More(M::Direct(D::Spacing(115))), "Line spacing 1.15", "1.15", Layout, "Paragraph"),
        cmd(More(M::Direct(D::Spacing(150))), "Line spacing 1.5", "1.5", Layout, "Paragraph"),
        cmd(More(M::Direct(D::Spacing(200))), "Line spacing 2.0", "2.0", Layout, "Paragraph"),
        cmd(More(M::Direct(D::IndentMore)), "Increase indent", ">|", Layout, "Paragraph"),
        cmd(More(M::Direct(D::IndentLess)), "Decrease indent", "|<", Layout, "Paragraph"),
        cmd(More(M::Direct(D::Border)), "Paragraph border", "[ ]", Layout, "Paragraph"),
        cmd(Quit, "Quit", "X", File, "Exit"),
        cmd(More(M::Help(H::Check)), "Check for updates", "Up", File, "Help"),
        cmd(More(M::Help(H::AtStart)), "Check for updates at start", "Au", File, "Help"),
        cmd(More(M::Help(H::CrashReport)), "Copy crash report", "Cr", File, "Help"),
        cmd(Undo, "Undo", "<-", Home, "Undo"),
        cmd(Redo, "Redo", "->", Home, "Undo"),
        cmd(Bold, "Bold", "B", Home, "Font"),
        cmd(Italic, "Italic", "I", Home, "Font"),
        cmd(Underline, "Underline", "U", Home, "Font"),
        cmd(More(M::Strong), "Strong", "S", Home, "Font"),
        cmd(More(M::Emphasis), "Emphasis", "E", Home, "Font"),
    ];
    for (name, action, _) in ALIGNMENTS {
        v.push(cmd(action, name, "=", Home, "Paragraph"));
    }
    for (name, action, _) in BLOCK_TYPES {
        v.push(cmd(action, name, "¶", Home, "Styles"));
    }
    for (i, name) in ledger_model::PARA_STYLES.iter().enumerate() {
        if !matches!(*name, "Normal" | "Heading 1" | "Heading 2" | "Heading 3") {
            v.push(cmd(More(M::Style(i as u8)), name, "¶", Home, "Styles"));
        }
    }
    v.push(cmd(More(M::Styles), "Styles…", "Aa", Home, "Styles"));
    v.extend([
        cmd(More(M::Bullets), "Bullets", "*", Home, "Lists"),
        cmd(More(M::Numbering), "Numbering", "1.", Home, "Lists"),
        cmd(More(M::ListShallower), "Decrease list level", "<", Home, "Lists"),
        cmd(More(M::ListDeeper), "Increase list level", ">", Home, "Lists"),
        cmd(More(M::RestartNumbering), "Restart numbering at 1", "1", Home, "Lists"),
        cmd(More(M::ContinueNumbering), "Continue numbering", "n+", Home, "Lists"),
    ]);
    v.extend([
        cmd(MoveBlockUp, "Move block up", "Up", Layout, "Blocks"),
        cmd(MoveBlockDown, "Move block down", "Dn", Layout, "Blocks"),
        cmd(DeleteBlock, "Delete block", "Del", Layout, "Blocks"),
        cmd(ParagraphBelow, "Paragraph below", "¶", Insert, "Blocks"),
        cmd(PageBreak, "Page break", "Br", Insert, "Blocks"),
        cmd(InsertTable, "Table…", "Tb", Insert, "Table"),
        cmd(More(M::InsertPicture), "Picture…", "Pic", Insert, "Pictures"),
        cmd(More(M::PastePicture), "Picture from clipboard", "Pv", Insert, "Pictures"),
        cmd(More(M::PictureProperties), "Picture properties…", "Pr", PictureFormat, "Picture"),
        cmd(More(M::Link), "Link…", "Lk", Insert, "Links"),
        cmd(More(M::RemoveLink), "Remove link", "xLk", Insert, "Links"),
        cmd(More(M::OpenLink), "Open link", "Go", Insert, "Links"),
        cmd(More(M::Symbol), "Symbol…", "Sym", Insert, "Symbols"),
        cmd(More(M::Shape(ShapeKind::Rectangle)), "Rectangle", "[]", Insert, "Shapes"),
        cmd(More(M::Shape(ShapeKind::Rounded)), "Rounded box", "()", Insert, "Shapes"),
        cmd(More(M::Shape(ShapeKind::Line)), "Line", "--", Insert, "Shapes"),
        cmd(More(M::Shape(ShapeKind::Arrow)), "Arrow", "->", Insert, "Shapes"),
        cmd(More(M::Shape(ShapeKind::Callout)), "Callout", "[>", Insert, "Shapes"),
        cmd(More(M::ShapeProperties), "Shape properties…", "Shp", Insert, "Shapes"),
        cmd(More(M::PictureSideBySide), "Put with the block below, side by side", "2c", PictureFormat, "Arrange"),
        cmd(Chart(ChartAction::Insert), "Chart from selected cells…", "Ch", Insert, "Chart"),
        cmd(Chart(ChartAction::Properties(Side::Only)), "Chart properties…", "Pr", ChartDesign, "Chart"),
        cmd(Chart(ChartAction::Properties(Side::Left)), "Left chart properties…", "Pr", ChartDesign, "Chart"),
        cmd(Chart(ChartAction::Properties(Side::Right)), "Right chart properties…", "Pr", ChartDesign, "Chart"),
        cmd(Chart(ChartAction::SideBySide), "Put with the chart below, side by side", "2c", ChartFormat, "Arrange"),
        cmd(Chart(ChartAction::Split), "Split two-column row", "1c", ChartFormat, "Arrange"),
        cmd(PageSetup, "Page setup…", "Pg", Layout, "Page"),
    ]);
    for (name, action) in crate::table_style::MENU_ITEMS {
        if let Some(a) = action {
            v.push(cmd(Table(a), name, "Tb", TableLayout, table_group(a)));
        }
    }
    v.extend([
        cmd(NumberFormat, "Number format…", "0.0", TableDesign, "Format"),
        cmd(More(M::SheetView), "Sheet view", "Sh", TableDesign, "View"),
        cmd(More(M::TogglePrint), "Show in print", "Pr", TableDesign, "View"),
        cmd(More(M::Rules), "Conditional format…", "Cf", TableDesign, "Format"),
        cmd(More(M::LinkFile), "Link to file…", "Lk", TableDesign, "Data"),
        cmd(More(M::RefreshData), "Refresh data", "Rf", References, "Data"),
        cmd(TableStyle, "Table style…", "St", TableDesign, "Format"),
        cmd(TableProperties, "Table properties…", "Tp", TableDesign, "Format"),
        cmd(More(M::Names), "Names…", "Nm", References, "Formulas"),
        cmd(InsertField, "Field from selected cell", "[]", References, "Fields"),
        cmd(More(M::InsertCaption), "Insert caption", "Cap", References, "Captions"),
        cmd(More(M::CrossReference), "Cross-reference…", "Ref", References, "Captions"),
        cmd(More(M::Footnote), "Footnote…", "Fn", References, "Footnotes"),
        cmd(More(M::SectionBreak), "Section break", "Sec", Insert, "Blocks"),
        cmd(More(M::Contents(ContentsKind::Headings)), "Table of contents", "TOC", References, "Contents"),
        cmd(More(M::Contents(ContentsKind::Tables)), "List of tables", "LoT", References, "Contents"),
        cmd(More(M::Contents(ContentsKind::Figures)), "List of figures", "LoF", References, "Contents"),
        cmd(ShowFormulas, "Show formulas", "fx", References, "Formulas"),
        cmd(More(M::Trace), "Trace calculation", "Tr", References, "Formulas"),
        cmd(More(M::RollClear), "Clear on roll forward", "Clr", TableDesign, "Format"),
        cmd(More(M::CheckCell), "Check cell (must be zero)", "=0", TableDesign, "Checks"),
        cmd(More(M::Cell(C::Num(N::Currency))), "Currency (Taka)", "Tk", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::Percent))), "Percent style", "%", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::Comma))), "Comma style", ",", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::MoreDecimals))), "Increase decimals", ".0+", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::FewerDecimals))), "Decrease decimals", ".0-", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::Lakh))), "Lakh and crore grouping", "L", TableDesign, "Number"),
        cmd(More(M::Cell(C::Num(N::DashZero))), "Zero as dash", "0-", TableDesign, "Number"),
        cmd(More(M::Cell(C::BordersDialog)), "Borders…", "[#]", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Bottom))), "Bottom border", "_", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Top))), "Top border", "^", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Left))), "Left border", "|.", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Right))), "Right border", ".|", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Outside))), "Outside borders", "[ ]", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::Inside))), "Inside borders", "+", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::All))), "All borders", "#", TableDesign, "Borders"),
        cmd(More(M::Cell(C::Edges(E::None))), "No borders", "x", TableDesign, "Borders"),
        cmd(More(M::Cell(C::FillDialog)), "Fill colour…", "Fill", TableDesign, "Fill"),
        cmd(More(M::Cell(C::NoFill)), "No fill", "x", TableDesign, "Fill"),
        cmd(More(M::Cell(C::CopyLook)), "Copy cell format", "Cp", TableDesign, "Painter"),
        cmd(More(M::Cell(C::PasteLook)), "Paste cell format", "Pf", TableDesign, "Painter"),
        cmd(More(M::DocUnit(DisplayUnit::Absolute)), "Show absolute figures", "1", Layout, "Units"),
        cmd(More(M::DocUnit(DisplayUnit::Thousand)), "Show figures in thousand", "K", Layout, "Units"),
        cmd(More(M::DocUnit(DisplayUnit::Million)), "Show figures in million", "M", Layout, "Units"),
        cmd(More(M::DocUnit(DisplayUnit::Lakh)), "Show figures in lakh", "L", Layout, "Units"),
        cmd(More(M::DocUnit(DisplayUnit::Crore)), "Show figures in crore", "Cr", Layout, "Units"),
        cmd(More(M::Comment(Co::New)), "New comment", "C+", Review, "Comments"),
        cmd(More(M::Comment(Co::Previous)), "Previous comment", "C<", Review, "Comments"),
        cmd(More(M::Comment(Co::Next)), "Next comment", "C>", Review, "Comments"),
        cmd(More(M::Comment(Co::Resolve)), "Resolve comment", "Cv", Review, "Comments"),
        cmd(More(M::Comment(Co::Delete)), "Delete comment", "Cx", Review, "Comments"),
        cmd(More(M::Comment(Co::Pane)), "Comments pane", "Cp", Review, "Comments"),
        cmd(More(M::RollIssues), "Roll-forward checklist…", "Chk", Review, "Monthly"),
        cmd(More(M::Compare), "Compare with last month…", "Cmp", Review, "Monthly"),
        cmd(More(M::Problems), "Problems", "!", Review, "Errors"),
        cmd(More(M::Spell(Sp::Next)), "Next misspelling", "Sp", Review, "Spelling"),
        cmd(More(M::Spell(Sp::Language(Language::EnglishUk))), "English (UK)", "UK", Review, "Spelling"),
        cmd(More(M::Spell(Sp::Language(Language::EnglishUs))), "English (US)", "US", Review, "Spelling"),
        cmd(More(M::Spell(Sp::Language(Language::Off))), "No spell check", "No", Review, "Spelling"),
        cmd(More(M::Review(Rv::Track)), "Track changes", "Tc", Review, "Changes"),
        cmd(More(M::Review(Rv::Previous)), "Previous change", "P<", Review, "Changes"),
        cmd(More(M::Review(Rv::Next)), "Next change", "N>", Review, "Changes"),
        cmd(More(M::Review(Rv::Accept)), "Accept change", "Ac", Review, "Changes"),
        cmd(More(M::Review(Rv::Reject)), "Reject change", "Rj", Review, "Changes"),
        cmd(More(M::Review(Rv::AcceptAll)), "Accept all changes", "AA", Review, "Changes"),
        cmd(More(M::Review(Rv::RejectAll)), "Reject all changes", "RA", Review, "Changes"),
        cmd(More(M::Review(Rv::Pane)), "Changes pane", "Ch", Review, "Changes"),
        cmd(ZoomIn, "Zoom in", "+", View, "Zoom"),
        cmd(ZoomOut, "Zoom out", "-", View, "Zoom"),
        cmd(ZoomReset, "Actual size (100%)", "1:1", View, "Zoom"),
        cmd(More(M::Review(Rv::View(V::Markup))), "Show markup", "Mk", View, "Changes shown"),
        cmd(More(M::Review(Rv::View(V::Final))), "Show without markup", "Fn", View, "Changes shown"),
        cmd(More(M::Review(Rv::View(V::Original))), "Show original", "Or", View, "Changes shown"),
        cmd(More(M::DataView), "Data view", "Dv", View, "Tables"),
        cmd(More(M::Unprinted), "Non-printing tables…", "Np", View, "Tables"),
        cmd(More(M::Look(L::Larger)), "Larger interface", "A+", View, "Appearance"),
        cmd(More(M::Look(L::Smaller)), "Smaller interface", "A-", View, "Appearance"),
        cmd(More(M::Look(L::DefaultSize)), "Default interface size", "A0", View, "Appearance"),
        cmd(More(M::Look(L::HighContrast)), "High contrast", "HC", View, "Appearance"),
    ]);
    v
}

fn table_group(a: crate::grid::TableAction) -> &'static str {
    use crate::grid::TableAction::*;
    match a {
        InsertRowAbove | InsertRowBelow | InsertColumnLeft | InsertColumnRight | DeleteRows | DeleteColumns => "Rows and columns",
        MoveRowsUp | MoveRowsDown | MoveColumnsLeft | MoveColumnsRight => "Move",
        MergeCells | UnmergeCells => "Merge",
        FillDown | FillRight | SortAscending | SortDescending => "Fill and sort",
        _ => "Alignment and width",
    }
}

/// Fuzzy search over the registry: the letters of `query` in order inside the
/// name (or the tab's name), earlier and tighter matches first.
pub fn search(query: &str, state: &State) -> Vec<Cmd> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(i32, Cmd)> = all()
        .into_iter()
        .filter_map(|c| {
            let hay: Vec<char> = c.name.to_lowercase().chars().collect();
            let (mut at, mut score, mut last) = (0usize, 0i32, None::<usize>);
            for ch in &q {
                let i = hay[at..].iter().position(|h| h == ch)? + at;
                score += match last {
                    Some(l) if i == l + 1 => 0,
                    Some(l) => (i - l) as i32,
                    None => i as i32 * 2,
                };
                last = Some(i);
                at = i + 1;
            }
            let word_start = hay.windows(2).any(|w| w[0] == ' ' && w[1] == q[0]) || hay[0] == q[0];
            Some((score - word_start as i32 * 3 + if state.enabled(c.action) { 0 } else { 100 }, c))
        })
        .collect();
    hits.sort_by_key(|(s, _)| *s);
    hits.into_iter().map(|(_, c)| c).collect()
}

/// Key tips for the buttons of a tab: a unique letter (or digit) each.
pub fn key_tips(cmds: &[Cmd]) -> Vec<(char, Action)> {
    let mut used: Vec<char> = vec![];
    let mut out = vec![];
    for c in cmds {
        let pick = c
            .name
            .chars()
            .filter(|ch| ch.is_ascii_alphabetic())
            .map(|ch| ch.to_ascii_uppercase())
            .chain('1'..='9')
            // Busy tabs (Home, P9-S10) run past letters and digits: punctuation keys next.
            .chain(['0', '-', '=', '[', ']', ';', ',', '.', '/'])
            .chain('A'..='Z')
            .find(|ch| !used.contains(ch));
        if let Some(ch) = pick {
            used.push(ch);
            out.push((ch, c.action));
        }
    }
    out
}

/// The registered command for an action, if any.
pub fn find(action: Action) -> Option<Cmd> {
    all().into_iter().find(|c| c.action == action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_once_with_a_name() {
        let v = all();
        for (i, c) in v.iter().enumerate() {
            assert!(!c.name.is_empty());
            assert!(v[i + 1..].iter().all(|d| d.action != c.action), "{} registered twice", c.name);
            assert!(v[i + 1..].iter().all(|d| d.name != c.name), "name {} used twice", c.name);
        }
    }

    #[test]
    fn search_finds_by_letters_in_order() {
        let s = State { writable: true, in_text: true, ..Default::default() };
        assert_eq!(search("bld", &s).first().map(|c| c.name), Some("Bold"));
        assert_eq!(search("pdf", &s).first().map(|c| c.name), Some("Export PDF…"));
        assert!(search("zzzq", &s).is_empty());
        // Enabled commands come before disabled ones.
        let hits = search("align", &s);
        assert!(s.enabled(hits[0].action));
    }

    #[test]
    fn key_tips_are_unique_per_tab() {
        let v = all();
        for t in Tab::ALL {
            let cmds: Vec<Cmd> = v.iter().copied().filter(|c| c.tab == t).collect();
            let tips = key_tips(&cmds);
            let mut keys: Vec<char> = tips.iter().map(|(k, _)| *k).collect();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), cmds.len(), "{t:?} has {} commands", cmds.len());
        }
    }

    #[test]
    fn contextual_tabs_follow_the_selection() {
        assert_eq!(Tab::shown(&State::default()).len(), 7);
        let t = Tab::shown(&State { on_table: true, ..Default::default() });
        assert!(t.contains(&Tab::TableDesign) && t.contains(&Tab::TableLayout) && !t.contains(&Tab::ChartDesign));
        let c = Tab::shown(&State { on_chart: true, ..Default::default() });
        assert!(c.contains(&Tab::ChartDesign) && c.contains(&Tab::ChartFormat));
    }

    #[test]
    fn disabled_without_a_document_position() {
        let s = State::default();
        assert!(!s.enabled(Action::Bold));
        assert!(!s.enabled(Action::Table(crate::grid::TableAction::DeleteRows)));
        assert!(s.enabled(Action::Open));
    }
}

#[cfg(test)]
mod key_tip_keys {
    #[test]
    fn every_key_tip_is_a_key() {
        for ch in ['0', '-', '=', '[', ']', ';', ',', '.', '/'] {
            assert!(eframe::egui::Key::from_name(&ch.to_string()).is_some(), "{ch}");
        }
    }
}
