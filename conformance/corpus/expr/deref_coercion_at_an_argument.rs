// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// TLDR: rustc deref-coerces at a function argument exactly as it does at a `let`
// annotation, and this build now does too. `takes(&b)` with `b: B` and an `impl Deref
// for B { type Target = A }` passes `&A`: rustc's `&*b`.
//
// Clap's `ArgMatcher` is the shape that needs it. `Command::_do_parse` writes
// `self.get_used_global_args(&matcher, &mut global_arg_vec)` where `get_used_global_args`
// declares `&ArgMatches`, and `ArgMatcher` derefs to `ArgMatches` — so the crate stopped
// at `command.rs:4370` on a coercion the `let` site already answered through
// `deref_walk`. The chain was reachable from one position only, and this is the second
// position that asks the same question.
//
// The value the coercion is built from is printed, so a rule that answered the call with
// the wrong pointee — or with a zeroed value — reads differently here.
// ---
use std::ops::Deref;

struct Inner {
    n: u32,
}

struct Outer {
    inner: Inner,
}

impl Deref for Outer {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.inner
    }
}

fn takes(inner: &Inner) {
    println!("{}", inner.n);
}

fn main() {
    let outer = Outer { inner: Inner { n: 7 } };
    takes(&outer);
}
