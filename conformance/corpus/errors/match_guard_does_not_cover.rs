// kind = "error"
// code = "E0004"
// ---
//
// A guarded arm covers nothing: the guard can be false, so the value it names is
// still free to reach the arms below it — and here none of them names `Some(_)` at
// all. Counting the guarded arm as covering `Some` would compile a match that
// falls off its own end when `n` is 3, which is the wrong program this row exists
// to prevent. The same match with an unguarded `Some(_)` arm is exhaustive.
fn classify(n: Option<i64>) -> i64 {
    match n {
        Some(value) if value > 10 => value,
        None => 0,
    }
}

fn main() {
    println!("{}", classify(Some(3)));
}
