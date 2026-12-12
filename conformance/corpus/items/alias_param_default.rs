// kind = "pass"
// stdout = "4\n3\n5\n13\n"
// exit = 0
// ---
//
// A type alias whose parameter carries a default, written the way anyhow writes
// `Result<T, E = Error>`: the two-parameter form spelled in full, the
// one-parameter form where the omitted argument takes the default, and a bare
// use where every parameter takes its default. The default is a struct the crate
// declares, so this also pins that a default is substituted as a type rather
// than read as "no argument".
#[derive(Copy, Clone)]
struct Boom {
    code: i64,
}

type Res<T, E = Boom> = Result<T, E>;

type Row<T = u8> = (T, u8);

fn ok() -> Res<i64> {
    Ok(4)
}

fn full() -> Res<i64, Boom> {
    Err(Boom { code: 3 })
}

fn other() -> Res<i64, u8> {
    Ok(5)
}

fn code(r: Res<i64>) -> i64 {
    match r {
        Ok(v) => v,
        Err(e) => e.code,
    }
}

fn main() {
    println!("{}", code(ok()));
    println!("{}", code(full()));
    println!("{}", match other() { Ok(v) => v, Err(_) => 0 });
    let p: Row = (6, 7);
    println!("{}", p.0 + p.1);
}
