// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// memchr 2.8.4's shape, which is the example that started this unit: a closure
// written inside a method, capturing `self`, with a bare parameter, passed on to an
// `impl FnMut(u8) -> bool` parameter. It is the case where the parameter's type has
// to come from two places at once — the body's call `self.confirm(b)` and the later
// bound at the use site — and it is the one a build that reads only the call site
// cannot compile.
//
// `find_raw` in memchr's `src/arch/all/memchr.rs` writes exactly this, minus the
// `unsafe fn` and the raw pointers this build has its own walls for.
// ---
fn take(mut f: impl FnMut(u8) -> bool) -> bool {
    f(3)
}

struct Searcher {
    needle: u8,
}

impl Searcher {
    fn confirm(&self, b: u8) -> bool {
        b == self.needle
    }

    fn find(&self) -> bool {
        let confirm = |b| self.confirm(b);
        take(confirm)
    }
}

fn main() {
    println!("{}", Searcher { needle: 3 }.find());
}
