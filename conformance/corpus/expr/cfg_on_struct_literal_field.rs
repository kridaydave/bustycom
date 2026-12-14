// kind = "pass"
// stdout = "cdef 11\n"
// exit = 0
//
// A `#[cfg]` on a struct-literal field decides whether that field is written at
// all — the expression half of the rule the declaration's own fields already get.
// `proc-macro2` writes `Cursor { rest, #[cfg(span_locations)] off: self.off + 1 }`
// where the `off` field is gated by the same cfg, so a build that keeps the
// initializer names a field the struct does not have (`E0560` on a program rustc
// builds). Both compilers print the same two lines.
// ---
struct Cursor<'a> {
    rest: &'a str,
    #[cfg(feature = "span_locations")]
    off: u32,
}

impl<'a> Cursor<'a> {
    fn new(rest: &'a str) -> Cursor<'a> {
        Cursor { rest }
    }

    fn advance(&self) -> Cursor<'a> {
        Cursor {
            rest: &self.rest[2..],
            #[cfg(feature = "span_locations")]
            off: 7,
        }
    }
}

struct Both {
    a: u8,
    #[cfg(feature = "span_locations")]
    b: u8,
}

fn main() {
    let c = Cursor::new("abcdef");
    let d = c.advance();
    let both = Both {
        a: 11,
        #[cfg(feature = "span_locations")]
        b: 3,
    };
    println!("{} {}", d.rest, both.a);
}
