// kind = "pass"
// stdout = "42\n6\n40\n42 100 300\n"
// exit = 0
//
// A `const fn` in three places: called at run time (the body is compiled like any
// other function's, so this must be a real call and not only an evaluation), read
// from a constant initialiser, and read as an array length — which is the one
// position where the value has to be known before anything runs.
//
// `pick` and `classify` are the shapes the evaluator supports beyond arithmetic:
// `if`/`else` and a `match` on integers, each selected by an arm. The answers are
// printed rather than asserted, so a wrong arm is a wrong number in the stdout both
// compilers have to agree on.
// ---
const fn double(x: u32) -> u32 {
    x * 2
}

const fn rows(n: usize) -> usize {
    n * 2
}

const fn scale(by: u32) -> u32 {
    by * 10
}

const fn pick(flag: bool, n: u32) -> u32 {
    if flag {
        n + 1
    } else {
        n - 1
    }
}

const fn classify(n: u32) -> u32 {
    match n {
        0 => 100,
        1 => 200,
        _ => 300,
    }
}

const X: u32 = double(21);

const TABLE: [u8; rows(3)] = [0u8; rows(3)];

struct Meter {
    at: u32,
}

impl Meter {
    const LIMIT: u32 = scale(4);
}

fn main() {
    println!("{}", double(21));
    println!("{}", TABLE.len());
    println!("{}", Meter::LIMIT);
    println!("{} {} {}", X, classify(0), classify(9));
}
