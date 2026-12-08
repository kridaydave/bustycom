// kind = "pass"
// stdout = "7\nok 3\n"
// exit = 0
//
// A crate that declares its own `String` and its own `Result` shadows the two
// names the prelude brings in: the `struct String` is constructed as a struct and
// `Result::Ok` is its own enum's variant, so neither the builtin string nor the
// prelude enum is reachable by that name.
// ---
struct String {
    n: i64,
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}

fn pick(b: bool) -> Result<i64, i64> {
    if b {
        Result::Ok(3)
    } else {
        Result::Err(4)
    }
}

fn main() {
    let s = String { n: 7 };
    println!("{}", s.n);
    match pick(true) {
        Result::Ok(v) => println!("ok {}", v),
        Result::Err(e) => println!("err {}", e),
    }
}
