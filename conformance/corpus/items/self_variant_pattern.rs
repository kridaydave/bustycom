// kind = "pass"
// stdout = "3 14\n5\n1 0\n1 2 9\n"
// exit = 0
//
// `Self` as the head of a *pattern* path, which is where `anstyle`'s
// `src/color.rs:38` stopped: `match self { Self::Ansi(c) -> .. }` inside an
// inherent impl refused with `E0433 cannot find type `Self` in this scope` while
// `Color::Ansi(c)` in the same place compiled. The pattern walk reached
// `try_type_path`, which started every path at a module and never asked the body
// for its own type; `Self` is resolved now at the head of that resolution
// (`Checker::self_head`), for the whole path when it is just `Self`.
//
// The three shapes the resolution has to reach:
//
//   - a tuple variant and a unit variant of an enum, in the enum's own impl;
//   - a named-field struct pattern, `Self { x, y }`, whose path is the qualifier;
//   - a *generic* enum's impl, where `Self` is an instantiation and the variants
//     live on the template `decompose` gives back — the scrutinee's `def` is the
//     same template, so the qualifier check still agrees with it.
//
// And the same head through the other three pattern forms, which reach it by
// different routes: `if let Self::A(v)`, a struct *variant* pattern
// `Self::B { n }` (where the `Self` is the qualifier, not the whole path), and
// the refutable binding with an `else` block (`let Self::A(v) .. else`).
// ---
enum Color {
    Ansi(u8),
    Rgb(u8, u8),
}

impl Color {
    fn render(self) -> u8 {
        match self {
            Self::Ansi(v) => v,
            Self::Rgb(r, _g) => r + 10,
        }
    }
}

struct P {
    x: u8,
    y: u8,
}

impl P {
    fn sum(self) -> u8 {
        match self {
            Self { x, y } => x + y,
        }
    }
}

enum Opt<T> {
    Some(T),
    None,
}

impl<T> Opt<T> {
    fn filled(self) -> u8 {
        match self {
            Self::Some(_) => 1,
            Self::None => 0,
        }
    }
}

enum E {
    A(u8),
    B { n: u8 },
}

impl E {
    fn iflet(self) -> u8 {
        if let Self::A(v) = self {
            v
        } else {
            0
        }
    }
    fn struct_variant(self) -> u8 {
        match self {
            Self::B { n } => n,
            _ => 0,
        }
    }
    fn let_else(self) -> u8 {
        let Self::A(v) = self else {
            return 9;
        };
        v
    }
}

fn main() {
    println!("{} {}", Color::Ansi(3).render(), Color::Rgb(4, 9).render());
    println!("{}", P { x: 2, y: 3 }.sum());
    let s: Opt<u8> = Opt::Some(7);
    let n: Opt<u8> = Opt::None;
    println!("{} {}", s.filled(), n.filled());
    println!("{} {} {}", E::A(1).iflet(), E::B { n: 2 }.struct_variant(), E::B { n: 3 }.let_else());
}
