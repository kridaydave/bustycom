// kind = "pass"
// stdout = "7\n0\n"
// exit = 0
// ---
// The scrutinee of a `match` written at an alias name, with both arms written
// through the same alias: `Res::Ok` and `Res::Err` are `Result`'s own variants.
// rustc resolves a variant path through a `type` alias, so an alias that is
// compared as *itself* against the scrutinee's enum answers `mismatched types:
// expected `Result`, found `Result`` for a legal program — the case that made
// every `tri!` expansion in serde_json unreadable.
struct MyErr;

type Res<T> = Result<T, MyErr>;

fn take(r: Res<u8>) -> u16 {
    match r {
        Res::Ok(v) => v as u16,
        Res::Err(_) => 0,
    }
}

fn main() {
    println!("{}", take(Res::Ok(7)));
    println!("{}", take(Res::Err(MyErr)));
}
