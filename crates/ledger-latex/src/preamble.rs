//! The preamble: fonts, packages, one command set per named style, and the
//! titles of contents and captions.

use std::fmt::Write as _;

use ledger_model::{Alignment, CharStyleName, FontFamily, NORMAL, ParaStyle, StyleSheet, heading_level, style_slug};

use crate::num;

/// Baseline distance Typst's default leading gives, as a multiple of the size.
pub(crate) const LEADING: f32 = 1.3;

/// The LaTeX name of a paragraph style's command: `Heading 1` is `lsHeadingOne`.
pub(crate) fn style_command(name: &str) -> String {
    let mut out = String::from("ls");
    let mut up = true;
    for c in style_slug(name).chars() {
        match c {
            'a'..='z' if up => {
                out.push(c.to_ascii_uppercase());
                up = false;
            }
            'a'..='z' => out.push(c),
            '0'..='9' => {
                out.push_str(["Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"][(c as u8 - b'0') as usize]);
                up = true;
            }
            _ => up = true,
        }
    }
    out
}

pub(crate) fn font_command(f: FontFamily) -> &'static str {
    match f {
        FontFamily::Serif => "\\rmfamily",
        FontFamily::Sans => "\\sffamily",
    }
}

/// Font, size, colour and shape of a paragraph style.
fn style_body(s: &ParaStyle) -> String {
    let mut o = format!(
        "{}\\fontsize{{{}pt}}{{{}pt}}\\selectfont\\color[HTML]{{{}}}",
        font_command(s.font),
        num(s.size_pt),
        num(s.size_pt * LEADING),
        s.color.hex()
    );
    o.push_str(if s.bold { "\\bfseries" } else { "\\mdseries" });
    o.push_str(if s.italic { "\\itshape" } else { "\\upshape" });
    match s.align {
        Some(Alignment::Center) => o.push_str("\\centering"),
        Some(Alignment::Right) => o.push_str("\\raggedleft"),
        _ => {}
    }
    o
}

const FONTS: &str = r"\usepackage{fontspec}
\setmainfont{LibertinusSerif}[Path=fonts/, Extension=.otf,
  UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
\setsansfont{SourceSans3}[Path=fonts/, Extension=.ttf,
  UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-It, BoldItalicFont=*-BoldIt]
\newfontfamily\ltaka{NotoSansBengali-Taka}[Path=fonts/, Extension=.ttf]
\usepackage{newunicodechar}
\newunicodechar{৳}{{\ltaka ৳}}
";

const PACKAGES: &str = r"\usepackage{xcolor}
\usepackage{graphicx}
\usepackage[normalem]{ulem}
\usepackage{ragged2e}
\usepackage{enumitem}
\setlist{leftmargin=7mm, labelwidth=5mm, labelsep=2mm, nosep, itemsep=0.6ex}
\usepackage{titlesec}
\usepackage{fancyhdr}
\usepackage{eso-pic}
\usepackage{caption}
\usepackage{tabularray}
% Tables are captioned by the paragraphs around them.
\DefTblrTemplate{firsthead,middlehead,lasthead}{default}{}
\DefTblrTemplate{firstfoot,middlefoot,lastfoot}{default}{}
\SetTblrOuter[longtblr]{presep=0pt}
% Highlighting that still breaks across lines.
\newcommand{\lhl}[2]{\bgroup\markoverwith{\textcolor[HTML]{#1}{\rule[-0.6ex]{1pt}{2.6ex}}}\ULon{#2}}
% Text across every page; \lwatermark is empty when there is none.
\newcommand{\lwatermark}{}
\AddToShipoutPictureBG{\ifx\lwatermark\empty\else\AtPageCenter{\makebox[0pt]{\rotatebox{35}{\rmfamily\bfseries
  \fontsize{64}{70}\selectfont\color[HTML]{E4E4E4}\lwatermark}}}\fi}
";

/// Everything between `\documentclass` and the page setup.
pub(crate) fn preamble(sheet: &StyleSheet) -> String {
    let mut out = String::new();
    out.push_str(FONTS);
    out.push_str(PACKAGES);
    out.push_str("\n% Paragraph styles\n");
    for name in sheet.names() {
        let s = sheet.para(&name);
        let cmd = style_command(&name);
        let _ = writeln!(out, "\\newcommand{{\\{cmd}}}{{{}}}", style_body(&s));
        if name != NORMAL && heading_level(&name).is_none() {
            let _ = writeln!(
                out,
                "\\newenvironment{{{cmd}par}}{{\\par\\addvspace{{{}pt}}\\begingroup\\{cmd}\\leftskip={}mm\\parindent={}mm\\relax}}\n  {{\\par\\endgroup{}\\addvspace{{{}pt}}}}",
                num(s.space_before_pt),
                num(s.indent_mm),
                num(s.first_line_mm),
                if s.keep_with_next { "\\nopagebreak" } else { "" },
                num(s.space_after_pt),
            );
        }
    }
    out.push_str("\n% Character styles\n");
    for c in CharStyleName::ALL {
        let s = sheet.char(c);
        let mut body = "#1".to_string();
        if let Some(col) = s.color {
            body = format!("\\textcolor[HTML]{{{}}}{{{body}}}", col.hex());
        }
        if s.italic {
            body = format!("\\textit{{{body}}}");
        }
        if s.bold {
            body = format!("\\textbf{{{body}}}");
        }
        let _ = writeln!(out, "\\newcommand{{\\ls{}}}[1]{{{body}}}", c.name());
    }
    out.push_str("\n% Headings: unnumbered, as in Ledger\n\\setcounter{secnumdepth}{0}\n\\setcounter{tocdepth}{3}\n");
    for (level, section) in [(1, "section"), (2, "subsection"), (3, "subsubsection")] {
        let name = format!("Heading {level}");
        let s = sheet.para(&name);
        let _ = writeln!(out, "\\titleformat{{\\{section}}}{{\\{}\\RaggedRight}}{{}}{{0pt}}{{}}", style_command(&name));
        let _ = writeln!(out, "\\titlespacing*{{\\{section}}}{{0pt}}{{{}pt}}{{{}pt}}", num(s.space_before_pt), num(s.space_after_pt));
    }
    let caption = sheet.para("Caption");
    let _ = writeln!(
        out,
        "\\captionsetup{{font={{}}, textfont={{}}, labelfont={{}}, labelsep=colon, singlelinecheck=false, justification=raggedright, skip=0pt, position=bottom}}\n\
         \\DeclareCaptionFont{{ledger}}{{\\{}}}\n\\captionsetup{{font=ledger, aboveskip={}pt, belowskip={}pt}}",
        style_command("Caption"),
        num(caption.space_before_pt),
        num(caption.space_after_pt),
    );
    out.push_str("\\usepackage[hidelinks]{hyperref}\n");
    out.push_str("\\renewcommand{\\contentsname}{Contents}\n\\renewcommand{\\listtablename}{List of tables}\n\\renewcommand{\\listfigurename}{List of figures}\n");
    let normal = sheet.para(NORMAL);
    let _ = writeln!(
        out,
        "\\setlength{{\\parskip}}{{{}pt}}\n\\setlength{{\\parindent}}{{{}mm}}\n\\setlength{{\\RaggedRightParindent}}{{\\parindent}}",
        num(normal.space_after_pt),
        num(normal.first_line_mm)
    );
    out
}
