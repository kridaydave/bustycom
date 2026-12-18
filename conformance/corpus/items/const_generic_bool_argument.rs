// kind = "pass"
// stdout = "flag false\nflagged true\n"
// exit = 0
//
// A `bool` const argument: `Flag<false>` in a return type, `HasIterator<true>` in an
// `impl` header and in a call. `const_param_type` admits `bool` for exactly this
// ("`bool` and `char` are values too"), but the argument reader took integer
// literals only, so the two words were `TySrc::Unsupported` and every mention of them
// refused with "that type is not implemented in this build".
//
// `quote` names `HasIterator<true>` 19 times and `HasIterator<false>` beside it
// (`runtime.rs:23-65`: four `BitOr` impls and the `CheckHasIterator` bound), which is
// what makes a repetition's "does any interpolation iterate" question a type.
//
// The argument is read where a *signature* writes it. The fast body parser still
// reads `false` in a `let` annotation as a type name, so a body-level spelling of the
// same type is refused by name rather than read both ways.
// ---
struct Flag<const B: bool>;

struct HasIterator<const B: bool>;

impl Flag<false> {
    fn word(&self) -> &'static str {
        "false"
    }
}

impl Flag<true> {
    fn word(&self) -> &'static str {
        "true"
    }
}

fn flagged() -> Flag<true> {
    Flag
}

fn has() -> HasIterator<true> {
    HasIterator
}

fn plain() -> Flag<false> {
    Flag
}

impl std::ops::BitOr<HasIterator<false>> for HasIterator<true> {
    type Output = HasIterator<true>;

    fn bitor(self, _rhs: HasIterator<false>) -> HasIterator<true> {
        self
    }
}

fn main() {
    let a = plain();
    let _has = has;
    println!("flag {}", a.word());
    println!("flagged {}", flagged().word());
}
