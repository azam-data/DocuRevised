//! The blocks of a document, each under a comment naming it.

use std::fmt::Write as _;

use ledger_model::{
    Alignment, Block, BlockId, BlockKind, CaptionKind, ColumnItem, ContentsKind, ImageSpec, ListKind, NORMAL, Paragraph, heading_level,
};

use crate::escape::escape;
use crate::num;
use crate::preamble::style_command;
use crate::text::{Ctx, label};

/// The list environments open at the moment, outermost first.
#[derive(Default)]
pub(crate) struct Lists(Vec<&'static str>);

impl Lists {
    pub fn close(&mut self, out: &mut String) {
        self.set_depth(0, "", out);
    }

    fn set_depth(&mut self, depth: usize, env: &'static str, out: &mut String) {
        while self.0.len() > depth || (self.0.len() == depth && depth > 0 && self.0[depth - 1] != env) {
            let e = self.0.pop().unwrap();
            let _ = writeln!(out, "{}\\end{{{e}}}", "  ".repeat(self.0.len()));
        }
        let had = self.0.len();
        while self.0.len() < depth {
            // A list opened just now has no item yet; one is needed to hold the next.
            if self.0.len() > had {
                let _ = writeln!(out, "{}\\item[]", "  ".repeat(self.0.len()));
            }
            let _ = writeln!(out, "{}\\begin{{{env}}}", "  ".repeat(self.0.len()));
            self.0.push(env);
        }
    }
}

/// Direct alignment and formatting around a paragraph's text.
fn formatted(p: &Paragraph, body: String) -> String {
    let f = &p.format;
    let mut rules = String::new();
    match p.align {
        Alignment::Center => rules.push_str("\\centering "),
        Alignment::Right => rules.push_str("\\raggedleft "),
        Alignment::Justify => rules.push_str("\\justifying "),
        Alignment::Left => {}
    }
    if let Some(pct) = f.line_pct {
        let _ = write!(rules, "\\linespread{{{}}}\\selectfont ", num(f32::from(pct) / 100.0));
    }
    if let Some(m) = f.indent_mm {
        let _ = write!(rules, "\\leftskip={m}mm ");
    }
    if let Some(m) = f.first_mm {
        let _ = write!(rules, "\\parindent={m}mm ");
    }
    let mut body = body;
    if f.shading.is_some() || f.border {
        let fill = f.shading.map_or("FFFFFF".to_string(), |c| c.hex());
        let frame = if f.border { "5A5A5A".to_string() } else { fill.clone() };
        body = format!(
            "\\noindent\\fcolorbox[HTML]{{{frame}}}{{{fill}}}{{\\parbox{{\\dimexpr\\linewidth-2\\fboxsep-2\\fboxrule}}{{{rules}{body}}}}}"
        );
        rules.clear();
    }
    let before = f.before_pt.map(|b| format!("\\addvspace{{{b}pt}}\n")).unwrap_or_default();
    let after = f.after_pt.map(|a| format!("\\par\\addvspace{{{a}pt}}")).unwrap_or_default();
    if rules.is_empty() {
        format!("{before}{body}\\par{after}")
    } else {
        format!("{before}{{{rules}{body}\\par}}{after}")
    }
}

fn paragraph(cx: &Ctx, id: BlockId, p: &Paragraph) -> String {
    let mut body = cx.runs(&p.runs);
    if let Some(kind) = p.caption {
        let kind = match kind {
            CaptionKind::Table => "table",
            CaptionKind::Figure => "figure",
        };
        let rules = match p.align {
            Alignment::Center => "\\captionsetup{justification=centering}",
            Alignment::Right => "\\captionsetup{justification=raggedleft}",
            _ => "",
        };
        return format!("{{{rules}\\captionof{{{kind}}}[{}]{{{body}}}\\label{{{}}}}}", cx.plain(&p.runs), label(id));
    }
    if body.is_empty() {
        body = "\\mbox{}".into();
    }
    let text = formatted(p, body);
    match p.style.as_deref() {
        Some(s) if s != NORMAL && heading_level(s).is_none() => {
            let env = format!("{}par", style_command(s));
            format!("\\begin{{{env}}}\n{text}\n\\end{{{env}}}")
        }
        _ => text,
    }
}

fn heading(cx: &Ctx, id: BlockId, level: u8, p: &Paragraph) -> String {
    let cmd = match level {
        0 | 1 => "section",
        2 => "subsection",
        3 => "subsubsection",
        _ => "paragraph",
    };
    let body = cx.runs(&p.runs);
    let plain = cx.plain(&p.runs);
    let align = match p.align {
        Alignment::Center => "\\centering ",
        Alignment::Right => "\\raggedleft ",
        _ => "",
    };
    format!("\\{cmd}[{{{plain}}}]{{{align}{body}}}\\label{{{}}}", label(id))
}

pub(crate) fn image(i: &ImageSpec, cx: &Ctx) -> String {
    if !cx.doc.media.contains_key(&i.media) {
        return format!("\\fbox{{\\parbox[c][2cm]{{0.9\\linewidth}}{{Picture missing: {}}}}}", escape(&i.media));
    }
    format!("\\includegraphics[width={}\\linewidth]{{media/{}}}", num(f32::from(i.width_pct.clamp(5, 100)) / 100.0), i.media)
}

/// A block's figure PDF, `pct` of the line.
fn figure(cx: &Ctx, b: BlockId, side: u8, pct: u8, align: Alignment) -> String {
    match cx.figures.get(&(b, side)) {
        Some(path) => {
            let width = num(f32::from(pct.clamp(5, 100)) / 100.0);
            aligned(align, format!("\\includegraphics[width={width}\\linewidth]{{{path}}}"))
        }
        None => "\\fbox{Figure could not be drawn}\\par".into(),
    }
}

fn aligned(a: Alignment, body: String) -> String {
    let env = match a {
        Alignment::Center => "center",
        Alignment::Right => "flushright",
        _ => return format!("\\noindent {body}\\par"),
    };
    format!("\\begin{{{env}}}\n{body}\n\\end{{{env}}}")
}

fn contents(kind: ContentsKind) -> String {
    match kind {
        ContentsKind::Headings => "\\tableofcontents",
        ContentsKind::Tables => "\\listoftables",
        ContentsKind::Figures => "\\listoffigures",
    }
    .into()
}

/// A block's LaTeX, or nothing. List items are wrapped by `lists`.
pub(crate) fn block(cx: &Ctx, b: &Block, markers: &std::collections::HashMap<BlockId, ledger_model::lists::Marker>, lists: &mut Lists, out: &mut String) {
    if let BlockKind::Paragraph { para } = &b.kind
        && let (Some(item), Some(marker)) = (para.list, markers.get(&b.id))
    {
        let env = if item.kind == ListKind::Bullet { "itemize" } else { "enumerate" };
        let level = usize::from(item.level.min(ledger_model::lists::MAX_LEVEL));
        if lists.0.is_empty() {
            out.push('\n');
        }
        lists.set_depth(level + 1, env, out);
        let _ = writeln!(out, "{}\\item[{}] {} % block {}", "  ".repeat(level), escape(&marker.text), cx.runs(&para.runs), b.id.0);
        return;
    }
    lists.close(out);
    let (what, body) = match &b.kind {
        BlockKind::Paragraph { para } => ("paragraph", paragraph(cx, b.id, para)),
        BlockKind::Heading { level, para } => ("heading", heading(cx, b.id, *level, para)),
        BlockKind::Table { table } => match cx.doc.tables.get(table) {
            Some(t) if cx.calc.prints_table(*table) => ("table", crate::tables::table(cx, t, cx.tables.get(&b.id))),
            _ => return,
        },
        BlockKind::Chart { chart } => {
            let pct = cx.doc.charts.get(chart).map_or(100, |c| c.width_pct);
            ("chart", figure(cx, b.id, 0, pct, Alignment::Center))
        }
        BlockKind::Columns { left, right } => {
            let side = |n: u8, c: &Option<ColumnItem>| match c {
                Some(ColumnItem::Image(i)) if !i.media.ends_with(".svg") => image(i, cx),
                Some(_) => figure(cx, b.id, n, 100, Alignment::Left),
                None => String::new(),
            };
            let page = |s: String| format!("\\begin{{minipage}}[t]{{\\dimexpr(\\linewidth-5mm)/2}}\n{s}\n\\end{{minipage}}");
            ("two columns", format!("\\noindent {}\\hspace{{5mm}}%\n{}\\par", page(side(1, left)), page(side(2, right))))
        }
        BlockKind::PageBreak => ("page break", "\\newpage".to_string()),
        BlockKind::Image { image: i } if i.media.ends_with(".svg") => ("picture", figure(cx, b.id, 0, i.width_pct, i.align)),
        BlockKind::Image { image: i } => ("picture", aligned(i.align, image(i, cx))),
        BlockKind::Contents { contents: k } => ("contents", contents(*k)),
        // Handled by the caller, which knows the section before.
        BlockKind::SectionBreak { .. } => return,
        // The figure is the full width, with the shape aligned inside it.
        BlockKind::Shape { .. } => ("shape", figure(cx, b.id, 0, 100, Alignment::Left)),
    };
    let _ = write!(out, "\n% block {}: {what}\n{body}\n", b.id.0);
}
