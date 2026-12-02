//! Chart data drawn as SVG (P5-S1). Coordinates are points: the layout scales
//! the picture to the text width, so a 480-wide chart prints at about 1:1.
//! Text uses Source Sans 3, the document's sans font (P9-S1); widths are estimated.

use std::f64::consts::PI;
use std::fmt::Write as _;

use ledger_model::{ChartKind, LegendPos};
use ledger_numfmt::format_number;

use crate::data::ChartData;
use crate::scale::Axis;

const FONT: &str = "Source Sans 3";
const INK: &str = "#222222";
const FAINT: &str = "#666666";
const GRID: &str = "#dddddd";
const AXIS: &str = "#888888";
const LIMIT: &str = "#b03a2e";
/// Data labels inside stacked bars.
const ON_BAR: &str = "#ffffff";
/// Series colours, in order; they repeat after the last.
pub const PALETTE: [&str; 8] =
    ["#3b6ea8", "#d9822b", "#5a9e6f", "#b5485d", "#7c6bb0", "#8c7b5e", "#4fa3b5", "#a3a33b"];

const PAD: f64 = 8.0;
const TITLE: f64 = 13.0;
const LABEL: f64 = 9.0;
const DATA: f64 = 8.0;
const AXIS_TITLE: f64 = 10.0;

fn colour(i: usize) -> &'static str {
    PALETTE[i % PALETTE.len()]
}

/// The chart as a standalone SVG document `w` by `h` points.
pub fn render(d: &ChartData, w: f64, h: f64) -> String {
    let mut s = Svg::new(w, h);
    let mut area = Rect { left: PAD, top: PAD, right: w - PAD, bottom: h - PAD };
    if !d.title.trim().is_empty() {
        s.text(w / 2.0, area.top + TITLE, TITLE, "middle", INK, true, &fit(&d.title, TITLE, w - 2.0 * PAD));
        area.top += TITLE + 8.0;
    }
    let pie = d.kind == ChartKind::Pie;
    let entries: Vec<(String, &str)> = if pie {
        d.categories.iter().enumerate().map(|(i, c)| (c.clone(), colour(i))).collect()
    } else {
        d.series.iter().enumerate().map(|(i, x)| (x.name.clone(), colour(i))).collect()
    };
    match d.legend {
        LegendPos::None => {}
        LegendPos::Bottom => area.bottom -= legend_bottom(&mut s, &entries, w, area.bottom) + 4.0,
        LegendPos::Right => area.right -= legend_right(&mut s, &entries, &area) + 6.0,
    }
    if pie {
        draw_pie(&mut s, d, area);
    } else {
        draw_axes(&mut s, d, area);
    }
    s.finish()
}

/// A plain box with a message, for a chart that cannot be drawn.
pub fn message(text: &str, w: f64, h: f64) -> String {
    let mut s = Svg::new(w, h);
    let _ = write!(
        s.out,
        "<rect x='0.5' y='0.5' width='{}' height='{}' fill='#f8f8f8' stroke='#cccccc'/>",
        n(w - 1.0),
        n(h - 1.0)
    );
    s.text(w / 2.0, h / 2.0 + 4.0, LABEL + 2.0, "middle", FAINT, false, text);
    s.finish()
}

#[derive(Clone, Copy)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// Legend entries in centred lines along the bottom; returns the height used.
fn legend_bottom(s: &mut Svg, entries: &[(String, &str)], w: f64, bottom: f64) -> f64 {
    let max = w - 2.0 * PAD;
    let width = |name: &str| (14.0 + text_width(name, LABEL)).min(max);
    let mut lines: Vec<Vec<usize>> = vec![vec![]];
    let mut used = 0.0;
    for (i, (name, _)) in entries.iter().enumerate() {
        let e = width(name) + 12.0;
        if used + e > max && !lines.last().unwrap().is_empty() {
            lines.push(vec![]);
            used = 0.0;
        }
        lines.last_mut().unwrap().push(i);
        used += e;
    }
    let height = lines.len() as f64 * 14.0;
    for (k, line) in lines.iter().enumerate() {
        let total: f64 = line.iter().map(|&i| width(&entries[i].0) + 12.0).sum::<f64>() - 12.0;
        let mut x = (w - total) / 2.0;
        let y = bottom - height + k as f64 * 14.0 + 10.0;
        for &i in line {
            let (name, c) = &entries[i];
            s.swatch(x, y - 8.0, c);
            s.text(x + 14.0, y, LABEL, "start", INK, false, &fit(name, LABEL, max - 14.0));
            x += width(name) + 12.0;
        }
    }
    height
}

/// Legend entries in a column at the right, centred vertically; returns the width used.
fn legend_right(s: &mut Svg, entries: &[(String, &str)], area: &Rect) -> f64 {
    let cap = (area.right - area.left) * 0.35;
    let width = entries.iter().map(|(n, _)| 14.0 + text_width(n, LABEL)).fold(0.0, f64::max).min(cap);
    let x = area.right - width;
    let mut y = (area.top + area.bottom) / 2.0 - entries.len() as f64 * 7.0 + 10.0;
    for (name, c) in entries {
        s.swatch(x, y - 8.0, c);
        s.text(x + 14.0, y, LABEL, "start", INK, false, &fit(name, LABEL, width - 14.0));
        y += 14.0;
    }
    width
}

/// Column, bar, line and combo charts: a value axis (two for a combo with a
/// second axis) and a category axis.
fn draw_axes(s: &mut Svg, d: &ChartData, mut a: Rect) {
    let horizontal = d.kind == ChartKind::Bar;
    let n = d.categories.len().max(1);
    let columns: Vec<usize> = (0..d.series.len()).filter(|&j| !d.series[j].line).collect();
    let segments = segments(d, &columns);
    // Value ranges: bar segment ends and line points, the limit on the main axis.
    let mut main: Vec<f64> = segments.iter().flat_map(|g| [g.from, g.to]).collect();
    let mut second: Vec<f64> = vec![];
    for x in d.series.iter().filter(|x| x.line) {
        let into = if x.secondary { &mut second } else { &mut main };
        into.extend(x.values.iter().flatten());
    }
    main.extend(d.limit.as_ref().map(|l| l.0));
    let span = |v: &[f64]| v.iter().fold((0.0f64, 0.0f64), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
    let axis = Axis::nice(span(&main).0, span(&main).1, 5);
    let axis2 = (!second.is_empty()).then(|| Axis::nice(span(&second).0, span(&second).1, 5));
    let labelled = |ax: &Axis, f: &str| -> Vec<(f64, String)> {
        ax.ticks().into_iter().map(|t| (t, format_number(t, f))).collect()
    };
    let ticks = labelled(&axis, &d.axis_format);
    let ticks2 = axis2.map(|ax| labelled(&ax, &d.secondary_format)).unwrap_or_default();
    let widest = |t: &[(f64, String)]| t.iter().map(|(_, l)| text_width(l, LABEL)).fold(0.0, f64::max);
    if d.data_labels {
        a.top += DATA;
    }
    // Axis titles: the category axis title goes with the categories.
    let (left_title, bottom_title) = if horizontal { (&d.x_title, &d.y_title) } else { (&d.y_title, &d.x_title) };
    if !left_title.trim().is_empty() {
        s.text_up(a.left + AXIS_TITLE, (a.top + a.bottom) / 2.0, AXIS_TITLE, left_title);
        a.left += AXIS_TITLE + 6.0;
    }
    if !bottom_title.trim().is_empty() {
        s.text((a.left + a.right) / 2.0, a.bottom - 2.0, AXIS_TITLE, "middle", INK, false, bottom_title);
        a.bottom -= AXIS_TITLE + 6.0;
    }
    let k = if d.stacked { 1 } else { columns.len().max(1) };
    if horizontal {
        let cat_w = d.categories.iter().map(|c| text_width(c, LABEL)).fold(0.0, f64::max);
        let cat_w = cat_w.min((a.right - a.left) * 0.35);
        a.left += cat_w + 6.0;
        a.bottom -= LABEL + 5.0;
        a.right -= ticks.last().map_or(0.0, |t| text_width(&t.1, LABEL)) / 2.0;
        if d.data_labels && !d.stacked {
            a.right -= d.series.iter().flat_map(|x| x.labels.iter()).map(|l| text_width(l, DATA)).fold(0.0, f64::max);
        }
        let x_of = |v: f64| a.left + axis.frac(v) * (a.right - a.left);
        for (t, label) in &ticks {
            let x = x_of(*t);
            s.line(x, a.top, x, a.bottom, if *t == 0.0 { AXIS } else { GRID });
            s.text(x, a.bottom + LABEL + 3.0, LABEL, "middle", FAINT, false, label);
        }
        let band = (a.bottom - a.top) / n as f64;
        for (i, c) in d.categories.iter().enumerate() {
            let y = a.top + band * (i as f64 + 0.5) + LABEL / 3.0;
            s.text(a.left - 4.0, y, LABEL, "end", INK, false, &fit(c, LABEL, cat_w));
        }
        let bh = band * 0.7 / k as f64;
        for g in &segments {
            let y = a.top + band * g.cat as f64 + band * 0.15 + bh * g.slot as f64;
            let (x0, x1) = (x_of(g.from), x_of(g.to));
            s.rect(x0.min(x1), y, (x1 - x0).abs(), bh, colour(g.series));
            if d.data_labels {
                let label = &d.series[g.series].labels[g.cat];
                let ty = y + bh / 2.0 + DATA / 3.0;
                if d.stacked {
                    s.text((x0 + x1) / 2.0, ty, DATA, "middle", ON_BAR, false, label);
                } else if g.to >= 0.0 {
                    s.text(x1 + 3.0, ty, DATA, "start", INK, false, label);
                } else {
                    s.text(x1 - 3.0, ty, DATA, "end", INK, false, label);
                }
            }
        }
        if let Some((v, label)) = &d.limit {
            let x = x_of(*v);
            s.dashed_line(x, a.top, x, a.bottom, LIMIT);
            s.text(x + 3.0, a.top + DATA, DATA, "start", LIMIT, false, label);
        }
        return;
    }
    a.left += widest(&ticks) + 6.0;
    if !ticks2.is_empty() {
        a.right -= widest(&ticks2) + 6.0;
    }
    a.bottom -= LABEL + 5.0;
    let y_of = |ax: &Axis, v: f64| a.bottom - ax.frac(v) * (a.bottom - a.top);
    for (t, label) in &ticks {
        let y = y_of(&axis, *t);
        s.line(a.left, y, a.right, y, if *t == 0.0 { AXIS } else { GRID });
        s.text(a.left - 4.0, y + LABEL / 3.0, LABEL, "end", FAINT, false, label);
    }
    if let Some(ax) = &axis2 {
        for (t, label) in &ticks2 {
            s.text(a.right + 4.0, y_of(ax, *t) + LABEL / 3.0, LABEL, "start", FAINT, false, label);
        }
    }
    let band = (a.right - a.left) / n as f64;
    let centre = |i: usize| a.left + band * (i as f64 + 0.5);
    for (i, c) in d.categories.iter().enumerate() {
        s.text(centre(i), a.bottom + LABEL + 3.0, LABEL, "middle", INK, false, &fit(c, LABEL, band - 2.0));
    }
    let bw = band * 0.7 / k as f64;
    for g in &segments {
        let left = a.left + band * g.cat as f64 + band * 0.15 + bw * g.slot as f64;
        let (y0, y1) = (y_of(&axis, g.from), y_of(&axis, g.to));
        s.rect(left, y0.min(y1), bw, (y1 - y0).abs(), colour(g.series));
        if d.data_labels {
            let label = &d.series[g.series].labels[g.cat];
            let (ty, fill) = if d.stacked {
                ((y0 + y1) / 2.0 + DATA / 3.0, ON_BAR)
            } else if g.to >= 0.0 {
                (y1 - 3.0, INK)
            } else {
                (y1 + DATA + 2.0, INK)
            };
            s.text(left + bw / 2.0, ty, DATA, "middle", fill, false, label);
        }
    }
    if let Some((v, label)) = &d.limit {
        let y = y_of(&axis, *v);
        s.dashed_line(a.left, y, a.right, y, LIMIT);
        s.text(a.right, y - 3.0, DATA, "end", LIMIT, false, label);
    }
    for (j, x) in d.series.iter().enumerate().filter(|(_, x)| x.line) {
        let ax = if x.secondary { axis2.as_ref().unwrap_or(&axis) } else { &axis };
        // A blank breaks the line: it is a gap, not zero.
        let points: Vec<_> = x.values.iter().enumerate().map(|(i, v)| v.map(|v| (centre(i), y_of(ax, v)))).collect();
        let mut run: Vec<(f64, f64)> = vec![];
        for p in points.iter().chain([&None]) {
            match p {
                Some(p) => run.push(*p),
                None => {
                    if run.len() > 1 {
                        s.polyline(&run, colour(j), x.dashed);
                    }
                    run.clear();
                }
            }
        }
        for (i, p) in points.iter().enumerate() {
            let Some((px, py)) = *p else { continue };
            s.dot(px, py, colour(j));
            if d.data_labels {
                s.text(px, py - 5.0, DATA, "middle", INK, false, &x.labels[i]);
            }
        }
    }
}

/// One bar: series, category, side-by-side slot, and the values it spans.
struct Segment {
    series: usize,
    cat: usize,
    slot: usize,
    from: f64,
    to: f64,
}

/// The bars of the column series. Stacked bars start where the previous bar of
/// the same sign ended; side-by-side bars start at zero.
fn segments(d: &ChartData, columns: &[usize]) -> Vec<Segment> {
    let mut out = vec![];
    let mut up = vec![0.0; d.categories.len()];
    let mut down = vec![0.0; d.categories.len()];
    for (slot, &j) in columns.iter().enumerate() {
        for (cat, v) in d.series[j].values.iter().enumerate() {
            let Some(v) = *v else { continue };
            let (from, slot) = if !d.stacked {
                (0.0, slot)
            } else {
                let base = if v >= 0.0 { &mut up[cat] } else { &mut down[cat] };
                let from = *base;
                *base += v;
                (from, 0)
            };
            out.push(Segment { series: j, cat, slot, from, to: from + v });
        }
    }
    out
}

/// A pie of the first series. Blank, zero and negative values get no slice.
fn draw_pie(s: &mut Svg, d: &ChartData, a: Rect) {
    let Some(x) = d.series.first() else { return };
    let total: f64 = x.values.iter().flatten().filter(|v| **v > 0.0).sum();
    let (cx, cy) = ((a.left + a.right) / 2.0, (a.top + a.bottom) / 2.0);
    if total <= 0.0 {
        s.text(cx, cy, LABEL + 2.0, "middle", FAINT, false, "No positive values to show");
        return;
    }
    let (mx, my) = if d.data_labels {
        let lw = x.labels.iter().map(|l| text_width(l, DATA)).fold(0.0, f64::max);
        (lw + 10.0, DATA + 8.0)
    } else {
        (0.0, 0.0)
    };
    let r = ((a.right - a.left) / 2.0 - mx).min((a.bottom - a.top) / 2.0 - my).max(10.0);
    let mut angle = -PI / 2.0;
    for (i, v) in x.values.iter().enumerate() {
        let Some(v) = v.filter(|v| *v > 0.0) else { continue };
        let sweep = v / total * 2.0 * PI;
        let (x0, y0) = (cx + r * angle.cos(), cy + r * angle.sin());
        let end = angle + sweep;
        let (x1, y1) = (cx + r * end.cos(), cy + r * end.sin());
        if sweep >= 2.0 * PI - 1e-9 {
            let _ = write!(s.out, "<circle cx='{}' cy='{}' r='{}' fill='{}'/>", n(cx), n(cy), n(r), colour(i));
        } else {
            let large = if sweep > PI { 1 } else { 0 };
            let _ = write!(
                s.out,
                "<path d='M{} {}L{} {}A{} {} 0 {large} 1 {} {}Z' fill='{}' stroke='#ffffff' stroke-width='1'/>",
                n(cx),
                n(cy),
                n(x0),
                n(y0),
                n(r),
                n(r),
                n(x1),
                n(y1),
                colour(i)
            );
        }
        if d.data_labels {
            let mid = angle + sweep / 2.0;
            let (lx, ly) = (cx + (r + 6.0) * mid.cos(), cy + (r + 6.0) * mid.sin() + DATA / 3.0);
            let anchor = if mid.cos() > 0.15 { "start" } else if mid.cos() < -0.15 { "end" } else { "middle" };
            let ly = if anchor == "middle" && mid.sin() > 0.0 { ly + DATA / 2.0 } else { ly };
            s.text(lx, ly, DATA, anchor, INK, false, &x.labels[i]);
        }
        angle = end;
    }
}

/// An SVG document being written.
struct Svg {
    out: String,
}

impl Svg {
    fn new(w: f64, h: f64) -> Self {
        let mut out = String::with_capacity(4096);
        let _ = write!(
            out,
            "<svg xmlns='http://www.w3.org/2000/svg' width='{w}pt' height='{h}pt' viewBox='0 0 {w} {h}' font-family='{FONT}'>",
            w = n(w),
            h = n(h)
        );
        Self { out }
    }

    fn finish(mut self) -> String {
        self.out.push_str("</svg>");
        self.out
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f64, y: f64, size: f64, anchor: &str, fill: &str, bold: bool, t: &str) {
        if t.is_empty() {
            return;
        }
        let weight = if bold { " font-weight='bold'" } else { "" };
        let _ = write!(
            self.out,
            "<text x='{}' y='{}' font-size='{}' text-anchor='{anchor}' fill='{fill}'{weight}>{}</text>",
            n(x),
            n(y),
            n(size),
            escape(t)
        );
    }

    /// Text read bottom to top, centred on (`x`, `y`).
    fn text_up(&mut self, x: f64, y: f64, size: f64, t: &str) {
        let _ = write!(
            self.out,
            "<text transform='translate({} {}) rotate(-90)' font-size='{}' text-anchor='middle' fill='{INK}'>{}</text>",
            n(x),
            n(y),
            n(size),
            escape(t)
        );
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, stroke: &str) {
        let _ = write!(
            self.out,
            "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{stroke}' stroke-width='0.6'/>",
            n(x0),
            n(y0),
            n(x1),
            n(y1)
        );
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str) {
        let _ = write!(self.out, "<rect x='{}' y='{}' width='{}' height='{}' fill='{fill}'/>", n(x), n(y), n(w), n(h));
    }

    fn swatch(&mut self, x: f64, y: f64, fill: &str) {
        self.rect(x, y, 9.0, 9.0, fill);
    }

    fn polyline(&mut self, points: &[(f64, f64)], stroke: &str, dashed: bool) {
        let pts: Vec<String> = points.iter().map(|(x, y)| format!("{},{}", n(*x), n(*y))).collect();
        let dash = if dashed { " stroke-dasharray='5 3'" } else { "" };
        let _ = write!(
            self.out,
            "<polyline points='{}' fill='none' stroke='{stroke}' stroke-width='1.8' stroke-linejoin='round'{dash}/>",
            pts.join(" ")
        );
    }

    fn dashed_line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, stroke: &str) {
        let _ = write!(
            self.out,
            "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{stroke}' stroke-width='1' stroke-dasharray='4 3'/>",
            n(x0),
            n(y0),
            n(x1),
            n(y1)
        );
    }

    fn dot(&mut self, x: f64, y: f64, fill: &str) {
        let _ = write!(self.out, "<circle cx='{}' cy='{}' r='2.6' fill='{fill}'/>", n(x), n(y));
    }
}

/// Estimated width of `t` at `size` points (Libertinus averages about half an em).
pub fn text_width(t: &str, size: f64) -> f64 {
    t.chars().count() as f64 * size * 0.5
}

/// `t`, shortened with an ellipsis to fit `max` points.
fn fit(t: &str, size: f64, max: f64) -> String {
    if text_width(t, size) <= max {
        return t.to_string();
    }
    let keep = ((max / (size * 0.5)) as usize).saturating_sub(1);
    let mut s: String = t.chars().take(keep).collect();
    s.push('…');
    s
}

/// A coordinate with at most one decimal.
fn n(v: f64) -> String {
    let v = (v * 10.0).round() / 10.0;
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

fn escape(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '\'' => s.push_str("&apos;"),
            '"' => s.push_str("&quot;"),
            c => s.push(c),
        }
    }
    s
}
