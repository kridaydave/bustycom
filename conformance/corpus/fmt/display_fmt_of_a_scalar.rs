// kind = "pass"
// stdout = "40, true, q, 1.5\n7 12 2.5\n40, true, q, 1.5\n40'q'true1.5\n"
// exit = 0
//
// `Display::fmt(&v, f)` and `Debug::fmt(&v, f)` over a scalar. rustc reaches
// core's `impl Display for i128` — a macro over every integer — and the derived
// `Debug`, and this build renders a number, a `bool`, a `char` and a float
// through its formatting machinery with no impl row for any of them. The call is
// therefore the expression `write!(f, "{}", v)` builds, over the same parts, so
// the two spellings cannot disagree about a value.
//
// serde_core writes exactly this in `src/ser/fmt.rs`: its `fmt_primitives!` arm
// is `fn serialize_i128(self, v: i128) -> fmt::Result { Display::fmt(&v, self) }`,
// one method per numeric type.
//
// Red on master's bustc:
//
//     error[E0277]: the trait bound `i128: Display` is not satisfied: `Display::fmt` has no impl for it
//
// Each family is here because a value's own rendering differs from its
// neighbour's: an `i128` past what an `i64` holds, `bool`'s words, a `char` as
// itself under `{}` and quoted under `{:?}`, and a float's shortest digits. A
// lowering that formatted every subject the same way fails at least one line,
// and one that read the address rather than the value fails all of them.
// ---
use std::fmt;

struct Line {
    id: i128,
    flag: bool,
    mark: char,
    ratio: f64,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.id, f)?;
        fmt::Display::fmt(", ", f)?;
        fmt::Display::fmt(&self.flag, f)?;
        fmt::Display::fmt(", ", f)?;
        fmt::Display::fmt(&self.mark, f)?;
        fmt::Display::fmt(", ", f)?;
        fmt::Display::fmt(&self.ratio, f)
    }
}

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.id, f)?;
        fmt::Debug::fmt(&self.mark, f)?;
        fmt::Debug::fmt(&self.flag, f)?;
        fmt::Debug::fmt(&self.ratio, f)
    }
}

fn main() {
    let line = Line { id: 40, flag: true, mark: 'q', ratio: 1.5 };
    println!("{}", line);
    let small: u8 = 7;
    let wide: usize = 12;
    let f32v: f32 = 2.5;
    println!("{} {} {}", small, wide, f32v);
    println!("{}", line);
    println!("{:?}", line);
}
