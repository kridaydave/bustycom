// A `match` whose scrutinee and both arm paths are written at an alias name:
// `Res::Ok`/`Res::Err` are `Result`'s own variants, because rustc resolves a
// variant path through a `type` alias. Comparing the alias as itself against the
// scrutinee's enum answered `expected `Result`, found `Result`` for a legal
// program, which is what made every `tri!` expansion in serde_json unreadable.
struct MyErr;

type Res<T> = Result<T, MyErr>;
type Again<T> = Res<T>;

fn take(r: Res<u8>) -> u16 {
    match r {
        Res::Ok(v) => v as u16,
        Res::Err(_) => 0,
    }
}

fn through_chain(r: Again<u8>) -> u16 {
    match r {
        Again::Ok(v) => v as u16,
        Again::Err(_) => 1,
    }
}

fn main() {
    println!("{}", take(Res::Ok(7)));
    println!("{}", take(Res::Err(MyErr)));
    println!("{}", through_chain(Again::Ok(4)));
}
