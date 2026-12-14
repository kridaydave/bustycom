//! What the fast body parser refuses, counted where every refusal passes through.
//!
//! [`super::parse_body_cfg`] is the one door: a body either comes back a tree or
//! comes back a [`Refusal`], and the driver then re-reads the body with `syn`. So
//! the counter lives on that door and nowhere else — one branch per body, none per
//! node — and it names each refusal by the sentence the parser stopped with and the
//! source text it stopped on. Those two together are the shape: `expected an
//! identifier, found `=>`` at `Some(x) =>` is a match arm spelling the fast parser
//! does not read, and a list of them sorted by count is the work list.
//!
//! The tally is thread-local and off unless `BUSTY_BODY_REFUSALS` is set, because
//! the refusal only costs anything once it has already failed: the counter must not
//! be able to make the fast arm slower than the `syn` arm it exists to retire.
//!
//! Counted are *attempts* and *refusals* over the whole run, so a body the driver
//! re-reads twice (the item pass and the nested-item hoist) appears twice, exactly
//! as the `syn` fallback runs twice for it.

use busty_span::Span;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One refusal shape: the parser's sentence, and the text it stopped on.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// Bodies refused with this sentence, at text matching this shape.
    pub bodies: u64,
    /// The line of the first body that was refused this way, trimmed.
    pub example: String,
}

/// Every shape the fast parser refused in this thread's run, and how often.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// Bodies handed to [`super::parse_body_cfg`].
    pub attempts: u64,
    /// Bodies it refused, so bodies `syn` read a second time.
    pub refused: u64,
    /// Keyed by `(why, at)`: the sentence and the text at the refusal span.
    pub shapes: BTreeMap<(String, String), Shape>,
}

thread_local! {
    static TALLY: RefCell<Tally> = RefCell::new(Tally::default());
}

/// Whether the tally is being kept: `BUSTY_BODY_REFUSALS` set to anything but `0`
/// or the empty string. A `OnceLock`, so the hot path is one atomic load.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("BUSTY_BODY_REFUSALS") {
        Ok(v) => !v.is_empty() && v != "0",
        Err(_) => false,
    })
}

/// One body offered to the fast parser.
pub fn note_attempt() {
    if !enabled() {
        return;
    }
    TALLY.with(|cell| cell.borrow_mut().attempts += 1);
}

/// One body it refused, with the shape that refused it.
///
/// `src` is the body text the parser read and `base` its absolute file offset, so
/// the example line is the source's own characters and not a re-rendering.
pub fn note_refusal(src: &str, base: u32, refusal: &super::Refusal) {
    if !enabled() {
        return;
    }
    let (at, example) = shape(src, base, refusal.span);
    TALLY.with(|cell| {
        let mut tally = cell.borrow_mut();
        tally.refused += 1;
        let row = tally.shapes.entry((refusal.message.clone(), at)).or_default();
        row.bodies += 1;
        if row.example.is_empty() {
            row.example = example;
        }
    });
}

/// The text at `span` (up to 24 bytes, on a `char` boundary) and the source line
/// it sits on (trimmed, up to 72 bytes) — what a reader needs to recognise the
/// construct without the file.
fn shape(src: &str, base: u32, span: Span) -> (String, String) {
    let lo = span.lo.saturating_sub(base) as usize;
    let lo = floor_char_boundary(src, lo.min(src.len()));
    let at = &src[lo..ceil_char_boundary(src, (lo + 24).min(src.len()))];
    let at = at.split('\n').next().unwrap_or("").trim().to_owned();
    let line_start = src[..lo].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[lo..].find('\n').map(|i| lo + i).unwrap_or(src.len());
    let mut example = src[line_start..line_end].trim().to_owned();
    if example.len() > 72 {
        example.truncate(ceil_char_boundary(&example, 72));
    }
    (at, example)
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn ceil_char_boundary(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i.min(s.len())
}

/// A copy of this thread's tally.
pub fn snapshot() -> Tally {
    TALLY.with(|cell| cell.borrow().clone())
}

/// Start counting again: a second file compiled on this thread is its own run.
pub fn reset() {
    TALLY.with(|cell| *cell.borrow_mut() = Tally::default());
}

/// The tally as the lines a run prints: the totals, then every shape by count.
///
/// Every row is printed — a truncated list would hide the long tail, and the long
/// tail is where the cheap conversions are: a shape with two bodies is a branch
/// this parser is one arm short of.
pub fn report(tally: &Tally) -> String {
    let mut out = format!(
        "body-refusals: {} bodies offered to the fast parser, {} refused (read again by syn)\n",
        tally.attempts, tally.refused
    );
    let mut rows: Vec<(&(String, String), &Shape)> = tally.shapes.iter().collect();
    rows.sort_by(|a, b| b.1.bodies.cmp(&a.1.bodies).then(a.0.cmp(b.0)));
    let width = rows.iter().map(|r| r.1.bodies.to_string().len()).max().unwrap_or(1);
    for ((why, at), shape) in rows {
        out.push_str(&format!(
            "  {:>width$}  {why}  at `{at}`  e.g. `{}`\n",
            shape.bodies,
            shape.example,
            width = width
        ));
    }
    out
}
