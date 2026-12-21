// A `Display` body that forwards to a field's own `fmt` — clap_builder's
// `impl std::fmt::Display for ValueRange`, whose body is
// `ok!(self.start_inclusive.fmt(f))` / `ok!("..".fmt(f))` and whose file never
// imports `Display` (`src/builder/range.rs:194`).
//
// Two things make that line work. The trait the impl header names is in scope for the
// body's method lookup — that rule already held for a user type's field. What was
// missing was the impl the call lands on: `u8`, `usize` and `bool` carried no
// `Display` row at all, so the call was `E0599 no method named fmt found` even when
// `Display` *was* imported. That is a floor row and not a scope rule.
//
// The direction that must not move is here too: `Both` implements both traits, and
// inside `impl Display` the field's `fmt` is `Display`'s while inside `impl Debug` it
// is `Debug`'s, with neither trait imported. A lookup that preferred the header's
// trait unconditionally would print `D` on both lines.

struct V(u8);

impl std::fmt::Display for V {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct B(bool);

impl std::fmt::Display for B {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct F(f64);

impl std::fmt::Display for F {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Both;

impl std::fmt::Display for Both {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("display")
    }
}

impl std::fmt::Debug for Both {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("debug")
    }
}

struct W(Both);

impl std::fmt::Display for W {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct WB(Both);

impl std::fmt::Debug for WB {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

fn main() {
    println!("{}", V(3));
    println!("{}", B(true));
    println!("{}", F(0.5));
    println!("{}", W(Both));
    println!("{:?}", WB(Both));
    println!("{} {}", V(7), W(Both));
}
