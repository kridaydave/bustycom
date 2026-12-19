// kind = "pass"
// stdout = "3 3 3 5 20\n"
// exit = 0
//
// A `static` initialiser that *binds* a name and reads it. The spelling matters:
// serde_json's `HEX0`/`HEX1` put their `Some(val) => …` arm inside a `const fn`
// body, which folds on a different path, so a case written that way passes while
// the form a user writes at item level — `match 3u32 { x => x }`, `Some(x) => x`,
// `{ let x = 3; x }`, `E::A(n) => n` — was refused with `E0425: cannot find value
// `x``, an error about a program rustc compiles.
//
// The names are the initialiser's own bindings. A constant runs at compile time,
// so a *body's* locals are still not names inside it; what changed is that the
// initialiser's own blocks are, which is what `const_scope_floor` records.
// ---
enum E {
    A(u32),
    B,
}

trait Has {
    const N: u32;
    fn make(v: u32) -> u32;
}

impl Has for u32 {
    const N: u32 = 9;
    fn make(v: u32) -> u32 {
        v + 1
    }
}

static ONE: u32 = match 3u32 { x => x };
static TWO: u32 = match Some(3u32) {
    Some(x) => x,
    None => 0,
};
static THREE: u32 = { let x = 3u32; x };
static FOUR: u32 = match E::A(5) {
    E::A(n) => n,
    E::B => 0,
};
static FIVE: u32 = match 7u32 {
    1 | 2 => <u32 as Has>::N,
    3..=9 => 20,
    _ => 0,
};

fn main() {
    println!("{} {} {} {} {}", ONE, TWO, THREE, FOUR, FIVE);
}
