// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// `#[test]` is rustc's `#[cfg(test)]` in disguise: a `#[test]` item exists only in
// a test build, so a library built as a dependency never lowers its body. The body
// here calls `dbg!`, which this build does not model; rustc drops the item from a
// non-test build and prints only `ok`. Anstyle carries a `#[test] fn` that calls
// `dbg!` (`style.rs:435`), which a dependency build must never reach.
// ---
fn helper() -> i32 {
    1
}

#[test]
fn t() {
    dbg!(helper());
    assert_eq!(helper(), 1);
}

fn main() {
    println!("ok");
}
