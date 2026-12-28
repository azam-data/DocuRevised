//! Text and block records: the document's blocks as one run of tokens in which
//! what was taken away still has its place, and the step from one state of the
//! blocks to the next.

use std::collections::{BTreeMap, HashMap};

use super::{Mark, Review, Seg, Stamp, Track};
use crate::range::{Item, items, para_of, runs, with_para};
use crate::{Block, BlockId, BlockKind, Paragraph, TextStyle};

/// The start of a block (a text block's kind has no text), or a character.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum What {
    Block(BlockId, BlockKind),
    Item(Item),
}

/// What a token looked like before.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Was {
    Kind(BlockKind),
    Style(TextStyle),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Token {
    pub what: What,
    pub mark: Mark,
    /// Only on [`Mark::Same`] tokens.
    pub was: Option<(Stamp, Was)>,
}

impl Token {
    fn plain(what: What) -> Self {
        Token { what, mark: Mark::Same, was: None }
    }

    pub fn live(&self) -> bool {
        !matches!(self.mark, Mark::Gone(_))
    }
}

/// Lengths of the common start and end.
pub(super) fn common<T: PartialEq>(a: &[T], b: &[T]) -> (usize, usize) {
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let s = a[p..].iter().rev().zip(b[p..].iter().rev()).take_while(|(x, y)| x == y).count();
    (p, s)
}

/// The kind without its text.
pub(super) fn bare(kind: &BlockKind) -> BlockKind {
    match para_of(kind) {
        Some(p) => with_para(kind, Paragraph { runs: Vec::new(), ..p.clone() }),
        None => kind.clone(),
    }
}

fn plain(blocks: &[Block], out: &mut Vec<What>) {
    for b in blocks {
        out.push(What::Block(b.id, bare(&b.kind)));
        if let Some(p) = para_of(&b.kind) {
            out.extend(items(p).into_iter().map(What::Item));
        }
    }
}

/// `segs` over the characters `live` of a block. Characters no segment counts
/// (a damaged file) are unchanged ones.
fn spread(segs: &[Seg], live: Vec<Item>, out: &mut Vec<Token>) {
    let mut live = live.into_iter();
    for seg in segs {
        match seg {
            Seg::Live { len, ins, was } => out.extend(live.by_ref().take(*len).map(|i| Token {
                what: What::Item(i),
                mark: ins.clone().map_or(Mark::Same, Mark::Ins),
                was: was.clone().map(|(s, w)| (s, Was::Style(w))),
            })),
            Seg::Gone { by, runs } => {
                let p = Paragraph { runs: runs.clone(), ..Default::default() };
                out.extend(items(&p).into_iter().map(|i| Token { what: What::Item(i), mark: Mark::Gone(by.clone()), was: None }));
            }
            Seg::GoneBlock { by, block } => {
                out.push(Token { what: What::Block(block.id, block.kind.clone()), mark: Mark::Gone(by.clone()), was: None });
            }
        }
    }
    out.extend(live.map(|i| Token::plain(What::Item(i))));
}

/// The tokens of `blocks`; with `head`, first what was taken away before them.
pub(super) fn tokens(review: &Review, blocks: &[Block], head: bool) -> Vec<Token> {
    let mut out = Vec::new();
    if head {
        spread(&review.head, Vec::new(), &mut out);
    }
    for b in blocks {
        let live = para_of(&b.kind).map(items).unwrap_or_default();
        let what = What::Block(b.id, bare(&b.kind));
        match review.blocks.get(&b.id) {
            None => {
                out.push(Token::plain(what));
                out.extend(live.into_iter().map(|i| Token::plain(What::Item(i))));
            }
            Some(t) => {
                out.push(Token {
                    what,
                    mark: t.ins.clone().map_or(Mark::Same, Mark::Ins),
                    was: t.was.clone().map(|(s, k)| (s, Was::Kind(k))),
                });
                spread(&t.segs, live, &mut out);
            }
        }
    }
    out
}

fn push_seg(segs: &mut Vec<Seg>, t: &Token) {
    let Token { what, mark, was } = t;
    match (what, mark) {
        (What::Block(id, kind), Mark::Gone(by)) => segs.push(Seg::GoneBlock { by: by.clone(), block: Block { id: *id, kind: kind.clone() } }),
        (What::Item(item), Mark::Gone(by)) => match segs.last_mut() {
            Some(Seg::Gone { by: b, runs: r }) if b == by => {
                // Joined below, once the stretch is complete.
                r.extend(runs(std::slice::from_ref(item)));
            }
            _ => segs.push(Seg::Gone { by: by.clone(), runs: runs(std::slice::from_ref(item)) }),
        },
        (What::Item(_), mark) => {
            let new_ins = if let Mark::Ins(s) = mark { Some(s.clone()) } else { None };
            let new_was = match was {
                Some((s, Was::Style(w))) => Some((s.clone(), *w)),
                _ => None,
            };
            match segs.last_mut() {
                Some(Seg::Live { len, ins, was }) if *ins == new_ins && *was == new_was => *len += 1,
                _ => segs.push(Seg::Live { len: 1, ins: new_ins, was: new_was }),
            }
        }
        (What::Block(..), _) => {}
    }
}

/// Neighbouring runs with the same look become one; unchanged text at the end is not written.
fn tidy(mut segs: Vec<Seg>) -> Vec<Seg> {
    for s in &mut segs {
        if let Seg::Gone { runs: r, .. } = s {
            *r = runs(&items(&Paragraph { runs: std::mem::take(r), ..Default::default() }));
        }
    }
    while matches!(segs.last(), Some(Seg::Live { ins: None, was: None, .. })) {
        segs.pop();
    }
    segs
}

/// Take `toks` apart: what was taken away before the first live block, and the
/// record of every live block (`None` when it has no change).
pub(super) fn split(toks: &[Token]) -> (Vec<Seg>, Vec<(BlockId, Option<Track>)>) {
    let mut head = Vec::new();
    let mut out: Vec<(BlockId, Track)> = Vec::new();
    for t in toks {
        match (&t.what, &t.mark) {
            (What::Block(id, _), Mark::Same | Mark::Ins(_)) => {
                let ins = if let Mark::Ins(s) = &t.mark { Some(s.clone()) } else { None };
                let was = match &t.was {
                    Some((s, Was::Kind(k))) => Some((s.clone(), k.clone())),
                    _ => None,
                };
                out.push((*id, Track { ins, was, segs: Vec::new() }));
            }
            _ => push_seg(out.last_mut().map_or(&mut head, |b| &mut b.1.segs), t),
        }
    }
    let done = out.into_iter().map(|(id, t)| {
        let t = Track { segs: tidy(t.segs), ..t };
        (id, (t != Track::default()).then_some(t))
    });
    (tidy(head), done.collect())
}

/// Two tokens are the same character, whatever it looks like.
fn same(a: &What, b: &What) -> bool {
    match (a, b) {
        (What::Item(Item::Ch(x, _)), What::Item(Item::Ch(y, _))) => x == y,
        (What::Item(x), What::Item(y)) => x == y,
        _ => false,
    }
}

/// Longest run of new blocks that keep their order: pairs (old, new) of indices.
fn anchors(old: &[&What], new: &[What]) -> Vec<(usize, usize)> {
    let at: HashMap<BlockId, usize> = old.iter().enumerate().filter_map(|(i, w)| if let What::Block(id, _) = w { Some((*id, i)) } else { None }).collect();
    let pairs: Vec<(usize, usize)> = new
        .iter()
        .enumerate()
        .filter_map(|(j, w)| if let What::Block(id, _) = w { at.get(id).map(|i| (*i, j)) } else { None })
        .collect();
    // Longest increasing subsequence of the old indices.
    let mut tails: Vec<usize> = Vec::new();
    let mut prev: Vec<Option<usize>> = Vec::with_capacity(pairs.len());
    for (k, p) in pairs.iter().enumerate() {
        let n = tails.partition_point(|&t| pairs[t].0 < p.0);
        prev.push(n.checked_sub(1).map(|n| tails[n]));
        if n == tails.len() { tails.push(k) } else { tails[n] = k }
    }
    let mut out = Vec::new();
    let mut k = tails.last().copied();
    while let Some(i) = k {
        out.push(pairs[i]);
        k = prev[i];
    }
    out.reverse();
    out
}

/// Words, and every other token on its own: ranges of `t`.
fn words(t: &[&What]) -> Vec<std::ops::Range<usize>> {
    let letter = |w: &What| matches!(w, What::Item(Item::Ch(c, _)) if c.is_alphanumeric());
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, w) in t.iter().enumerate() {
        match out.last_mut() {
            Some(r) if letter(w) && letter(t[i - 1]) => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// More pairs of words than this are not compared: the stretch counts as replaced.
const MAX_PAIRS: usize = 4_000_000;

/// Pair up equal tokens of two stretches: `add(old, new)`, in order.
fn pair(old: &[&What], new: &[&What], add: &mut dyn FnMut(usize, usize)) {
    let p = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let s = old[p..].iter().rev().zip(new[p..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
    (0..p).for_each(|i| add(i, i));
    let (om, nm) = (&old[p..old.len() - s], &new[p..new.len() - s]);
    let (ow, nw) = (words(om), words(nm));
    if !ow.is_empty() && !nw.is_empty() && ow.len() * nw.len() <= MAX_PAIRS {
        let eq = |a: &std::ops::Range<usize>, b: &std::ops::Range<usize>| a.len() == b.len() && om[a.clone()].iter().zip(&nm[b.clone()]).all(|(x, y)| same(x, y));
        let w = nw.len() + 1;
        let mut best = vec![0u32; (ow.len() + 1) * w];
        for i in (0..ow.len()).rev() {
            for j in (0..nw.len()).rev() {
                best[i * w + j] = if eq(&ow[i], &nw[j]) { best[(i + 1) * w + j + 1] + 1 } else { best[(i + 1) * w + j].max(best[i * w + j + 1]) };
            }
        }
        // Stretches of matched words; one that is only spaces and signs is no match.
        let (mut i, mut j) = (0, 0);
        let mut stretch: Vec<(usize, usize)> = Vec::new();
        let mut flush = |stretch: &mut Vec<(usize, usize)>| {
            let real = stretch.iter().any(|&(a, _)| !matches!(om[ow[a].start], What::Item(Item::Ch(c, _)) if !c.is_alphanumeric()));
            for (a, b) in stretch.drain(..).filter(|_| real) {
                ow[a].clone().zip(nw[b].clone()).for_each(|(x, y)| add(p + x, p + y));
            }
        };
        while i < ow.len() && j < nw.len() {
            if eq(&ow[i], &nw[j]) {
                stretch.push((i, j));
                (i, j) = (i + 1, j + 1);
            } else {
                flush(&mut stretch);
                if best[(i + 1) * w + j] >= best[i * w + j + 1] { i += 1 } else { j += 1 }
            }
        }
        flush(&mut stretch);
    }
    (0..s).for_each(|k| add(old.len() - s + k, new.len() - s + k));
}

/// For every new token the old one it is, in order.
fn align(old: &[&What], new: &[What]) -> Vec<Option<usize>> {
    let mut out = vec![None; new.len()];
    let refs: Vec<&What> = new.iter().collect();
    let (mut a, mut b) = (0, 0);
    let mut fixed = anchors(old, new);
    fixed.push((old.len(), new.len()));
    for (i, j) in fixed {
        pair(&old[a..i], &refs[b..j], &mut |x, y| out[b + y] = Some(a + x));
        if j < new.len() {
            out[j] = Some(i);
        }
        (a, b) = (i + 1, j + 1);
    }
    out
}

/// A style without its comment mark: comments are no formatting.
fn look(s: &TextStyle) -> TextStyle {
    TextStyle { comment: None, ..*s }
}

/// The token as it was before every change, for the record of its deletion.
pub(super) fn base(t: &Token) -> What {
    match (&t.what, &t.was) {
        (What::Block(id, _), Some((_, Was::Kind(k)))) => What::Block(*id, k.clone()),
        (What::Item(Item::Ch(c, s)), Some((_, Was::Style(w)))) => What::Item(Item::Ch(*c, TextStyle { comment: s.comment, ..*w })),
        (w, _) => w.clone(),
    }
}

/// `t` with its new content `now`.
fn updated(t: &Token, now: What, stamp: Option<&Stamp>) -> Token {
    let before = match (&t.what, &now) {
        (What::Block(_, a), What::Block(_, b)) if a != b => Some((Was::Kind(a.clone()), Was::Kind(b.clone()))),
        (What::Item(Item::Ch(_, a)), What::Item(Item::Ch(_, b))) if look(a) != look(b) => Some((Was::Style(look(a)), Was::Style(look(b)))),
        _ => None,
    };
    let was = match (before, stamp, &t.mark) {
        (Some((old, new)), Some(s), Mark::Same) => {
            let first = t.was.as_ref().map_or(old, |w| w.1.clone());
            (first != new).then(|| (s.clone(), first))
        }
        _ => t.was.clone(),
    };
    Token { what: now, mark: t.mark.clone(), was }
}

/// The tokens after an edit that left `new`: with a `stamp` the difference is
/// recorded, without one it becomes part of the original too.
fn merge(old: Vec<Token>, new: Vec<What>, stamp: Option<&Stamp>) -> Vec<Token> {
    let live: Vec<usize> = (0..old.len()).filter(|&i| old[i].live()).collect();
    let whats: Vec<&What> = live.iter().map(|&i| &old[i].what).collect();
    let matched = align(&whats, &new);
    // For each new token, up to where the old ones before it go first.
    let mut stops = vec![old.len(); new.len()];
    let mut stop = old.len();
    for (j, m) in matched.iter().enumerate().rev() {
        if let Some(k) = m {
            stop = live[*k];
        }
        stops[j] = stop;
    }
    let mut out = Vec::with_capacity(old.len() + 1);
    let mut at = 0;
    let pass = |from: &mut usize, to: usize, out: &mut Vec<Token>| {
        for t in &old[*from..to] {
            match (&t.mark, stamp) {
                (Mark::Gone(_), _) => out.push(t.clone()),
                (Mark::Same, Some(s)) => out.push(Token { what: base(t), mark: Mark::Gone(s.clone()), was: None }),
                _ => {}
            }
        }
        *from = to;
    };
    for (j, w) in new.into_iter().enumerate() {
        pass(&mut at, stops[j], &mut out);
        match matched[j] {
            Some(k) => {
                out.push(updated(&old[live[k]], w, stamp));
                at = live[k] + 1;
            }
            None => out.push(Token { what: w, mark: stamp.cloned().map_or(Mark::Same, Mark::Ins), was: None }),
        }
    }
    pass(&mut at, old.len(), &mut out);
    out
}

fn store(review: &mut Review, tracks: Vec<(BlockId, Option<Track>)>) {
    for (id, t) in tracks {
        match t {
            Some(t) => review.blocks.insert(id, t),
            None => review.blocks.remove(&id),
        };
    }
}

/// One block was edited and is still the same block.
pub(super) fn advance_block(review: &mut Review, old: &Block, new: &Block, stamp: Option<&Stamp>) {
    if old == new {
        return;
    }
    let mut now = Vec::new();
    plain(std::slice::from_ref(new), &mut now);
    let toks = merge(tokens(review, std::slice::from_ref(old), false), now, stamp);
    store(review, split(&toks).1);
}

/// The blocks `old` became `new`.
pub(super) fn advance(review: &mut Review, old: &[Block], new: &[Block], stamp: Option<&Stamp>) {
    if old == new {
        return;
    }
    let (p, s) = common(old, new);
    // With the block before, which holds the record of what is taken away after it.
    let from = p.saturating_sub(1);
    let (old, new) = (&old[from..old.len() - s], &new[from..new.len() - s]);
    let head = p == 0;
    let mut now = Vec::new();
    plain(new, &mut now);
    let toks = merge(tokens(review, old, head), now, stamp);
    let (first, tracks) = split(&toks);
    if head {
        review.head = first;
    }
    for b in old {
        review.blocks.remove(&b.id);
    }
    store(review, tracks);
}

pub(super) type Rebuilt = (Vec<Block>, Vec<Seg>, BTreeMap<BlockId, Track>);

/// The blocks and records that `toks` stand for. `None` when text would be left without a text block.
pub(super) fn rebuild(toks: &[Token]) -> Option<Rebuilt> {
    let mut blocks: Vec<(Block, Vec<Item>)> = Vec::new();
    for t in toks.iter().filter(|t| t.live()) {
        match &t.what {
            What::Block(id, kind) => blocks.push((Block { id: *id, kind: kind.clone() }, Vec::new())),
            What::Item(i) => {
                let (b, text) = blocks.last_mut()?;
                para_of(&b.kind)?;
                text.push(i.clone());
            }
        }
    }
    let blocks = blocks
        .into_iter()
        .map(|(b, text)| match para_of(&b.kind) {
            Some(p) => Block { id: b.id, kind: with_para(&b.kind, Paragraph { runs: runs(&text), ..p.clone() }) },
            None => b,
        })
        .collect();
    let (head, tracks) = split(toks);
    Some((blocks, head, tracks.into_iter().filter_map(|(id, t)| Some((id, t?))).collect()))
}
