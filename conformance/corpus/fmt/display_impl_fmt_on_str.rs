// kind = "pass"
// stdout = "ok\n"
// exit = 0
// ---
//
// Inside an impl of `Display`, a `.fmt(f)` call on a `&str` resolves to the
// trait being implemented rather than being ambiguous with another `fmt` impl.
struct K;

impl std::fmt::Display for K {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        "ok".fmt(f)
    }
}

fn main() {
    println!("{}", K);
}
