// kind = "pass"
// stdout = "reached\nSome(23)\nNone\n"
// exit = 0
//
// `?` inside two nested block expressions leaves the function, not either block:
// the second `?` has nothing to propagate, so the function answers `None` and the
// `reached` line is printed once, by the call that had a payload. The `a * 10 + b`
// tail is what proves the block produced a number rather than a tag, and a build
// that answered the `?` with a default instead of returning prints `reached` twice
// and `Some(0)` for the empty call.
//
// This case has no owned local alive when the `?` returns: the drops of a function
// that returns through `?` are a separate wall and this case does not claim them.
// ---
fn take(v: Option<i64>) -> Option<i64> {
    let total = {
        let a = v?;
        let b = {
            let inner = v?;
            inner + 1
        };
        a * 10 + b
    };
    println!("reached");
    Some(total)
}

fn main() {
    println!("{:?}", take(Some(2)));
    println!("{:?}", take(None));
}
