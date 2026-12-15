// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
// phrase = "reading that place twice would evaluate it twice"
//
// An indexed compound assignment whose *base* is a temporary: an increment through
// the index of a call's result has no place this build can name once, so binding
// the index alone would still call `make` twice. Refused by name rather than
// lowered into a second call — a program that allocated twice and printed `1`
// would look right.
// ---
fn make() -> [i64; 2] {
    [10, 20]
}

fn main() {
    let mut n = 0;
    make()[{
        n += 1;
        1
    }] += 5;
    println!("{}", n);
}
