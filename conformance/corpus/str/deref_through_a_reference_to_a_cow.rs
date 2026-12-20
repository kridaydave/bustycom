// kind = "pass"
// stdout = "2 4\n"
// exit = 0
// ---
// A method reached through a user `Deref` on a receiver that is **already a
// reference**: `rc.len()` where `rc: &Cow<'static, str>` and `Cow` derefs to `str`.
// The reborrow is `&*rc`, not `&rc` — `&rc` hands the callee the address of the
// reference, so a `match self` inside `deref` reads the variant tag out of the
// pointer's bytes and every answer after it is a stack address.
//
// This row exists because a change to how a reference to a *type parameter* is
// substituted in an instantiation printed exactly that: `two 94602266399424` where
// rustc prints `two 2`, in a workspace test rather than in the corpus. A suite that
// does not contain the shape is not evidence about the shape, so the shape is here:
// a value that runs and prints rustc's bytes, in one file, with no dependency and no
// generic item of its own.
use std::borrow::Cow;
use std::ops::Deref;

struct Wrap {
    s: String,
}

impl Deref for Wrap {
    type Target = str;
    fn deref(&self) -> &str {
        self.s.as_str()
    }
}

fn through_ref(w: &Wrap) -> usize {
    w.len()
}

fn main() {
    let cow: Cow<'static, str> = Cow::Borrowed("hi");
    let rc: &Cow<'static, str> = &cow;
    let wrap = Wrap { s: "four".to_string() };
    println!("{} {}", rc.len(), through_ref(&wrap));
}
