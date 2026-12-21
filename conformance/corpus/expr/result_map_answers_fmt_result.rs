// kind = "pass"
// stdout = "err\ntrue\ncarried 3\nok\n"
// exit = 0
//
// `map_err` and `map` whose answer is `Result<(), core::fmt::Error>` — the floor
// declares `core::fmt::Result` as a nominal two-variant enum of its own, so the
// answer's payload types are that declaration's variant fields rather than an
// application's arguments. MIR lowering read them out of `decompose`, which
// answers no arguments for a nominal type, and indexed the empty list
// (`busty-mir/src/lib.rs:7612`, `index out of bounds: the len is 0 but the index
// is 1`) instead of compiling a program rustc runs.
// ---
fn main() {
    let failed: Result<(), u8> = Err(9);
    let stopped = failed.map_err(|_| {
        println!("err");
        std::fmt::Error
    });
    println!("{}", stopped.is_err());
    let value: Result<u8, std::fmt::Error> = Ok(3);
    let mapped = value.map(|n| {
        println!("carried {}", n);
    });
    if mapped.is_ok() {
        println!("ok");
    }
}
