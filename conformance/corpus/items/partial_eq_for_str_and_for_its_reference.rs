// kind = "pass"
// stdout = "2 3\n"
// exit = 0
//
// `impl PartialEq<str> for V` beside `impl PartialEq<&str> for V` is two impls in
// rustc — the first takes the `?Sized` pointee, the second the reference — and one
// header's worth of arguments here, because this build spells both as `Ty::Str`
// (the two-word text value). Coherence then reported `E0119 conflicting
// implementations` on serde_json's `impl PartialEq<&str> for Value`.
//
// The written spelling of each argument is now kept per impl, and coherence reads
// it: two arguments that are one `Ty` here are two types when one header wrote the
// bare `str` and the other an explicit reference. `main` does not call either
// `eq` — this build refuses a method call with two applicable impls at `E0034`
// whatever the arguments settle, which is a separate wall — so the case pins the
// registration that used to fail.
// ---
struct V;

impl PartialEq<str> for V {
    fn eq(&self, other: &str) -> bool {
        other.len() == 2
    }
}

impl PartialEq<&str> for V {
    fn eq(&self, other: &&str) -> bool {
        other.len() == 3
    }
}

impl V {
    fn widths(&self) -> (usize, usize) {
        (2, 3)
    }
}

fn main() {
    let v = V;
    let (a, b) = v.widths();
    println!("{} {}", a, b);
}
