// kind = "pass"
// stdout = "first 7\ntaken first\ntaken second\ndrop second\ndrop first\n"
// exit = 0
//
// An enum with no `Drop` impl of its own gives its payload away: the binding takes
// the field, the enum's own glue releases nothing it no longer owns, and the value
// that left runs its `Drop` exactly once, where the binding that holds it ends.
//
// The payload type having a `Drop` is what makes that visible: a second release
// would print a second line, or read a buffer already freed. rustc prints the same
// five lines, and valgrind reports every allocation freed with no invalid read.
// ---
struct Track(&'static str);

impl Drop for Track {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

enum E {
    A(Track, u8),
    B(Track),
}

fn take(e: E) -> Track {
    match e {
        E::A(t, n) => {
            println!("{} {}", t.0, n);
            t
        }
        E::B(t) => t,
    }
}

fn main() {
    let t = take(E::A(Track("first"), 7));
    println!("taken {}", t.0);
    let u = take(E::B(Track("second")));
    println!("taken {}", u.0);
}
