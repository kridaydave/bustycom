// kind = "pass"
// stdout = "3\n3\nD\nB\n5\nhi\n"
// exit = 0
//
// A `Display` body that forwards to a field's own `fmt` — clap_builder's
// `impl std::fmt::Display for ValueRange`, whose body is
// `ok!(self.start_inclusive.fmt(f))` and `ok!("..".fmt(f))` and whose file never
// imports `Display` (`src/builder/range.rs:194`). Nothing here does either: every
// trait is written by its full path, which is the spelling clap uses.
//
// Two things make that line work, and this case pins both:
//
// * the trait the impl header names is in scope for the body's method lookup, so
//   `self.0.fmt(f)` resolves with no `use`; and
// * the scalar carries the impl the call lands on. `u8`, `usize` and `bool` had no
//   `Display` row at all, so the call was `E0599 no method named fmt found for u8`
//   even when `Display` *was* imported — a missing floor row, not a scope rule.
//
// **The direction that must not move:** where the header's trait is not the one
// rustc picks, the header's must not win. `Both` implements `Display` (writing `D`)
// and `Debug` (writing `B`); inside `impl Display for W` the field's `fmt` is
// `Display`'s and inside `impl Debug for WB` it is `Debug`'s, with neither trait
// imported. A lookup that preferred the header's trait unconditionally would print
// `D` on the `Debug` line too.
//
// The `Add` shape is the same rule over a different trait: `N`'s own header answers
// its field's arithmetic. `u8.add` — the *method* spelling of `u8 + u8` — is not
// built here (this floor carries no operator impls for the scalars), so the body
// uses the inherent `wrapping_add` and the field's type is what the case is about.
// ---
struct V(u8);

impl std::fmt::Display for V {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Bare(usize);

impl std::fmt::Display for Bare {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Both;

impl std::fmt::Display for Both {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("D")
    }
}

impl std::fmt::Debug for Both {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("B")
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

struct N(u8);

impl std::ops::Add for N {
    type Output = N;

    fn add(self, rhs: N) -> N {
        N(self.0.wrapping_add(rhs.0))
    }
}

struct S(String);

impl std::fmt::Display for S {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

fn main() {
    println!("{}", V(3));
    println!("{}", Bare(3));
    println!("{}", W(Both));
    println!("{:?}", WB(Both));
    println!("{}", (N(2) + N(3)).0);
    println!("{}", S(String::from("hi")));
}
