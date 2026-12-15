// kind = "pass"
// stdout = "7 7\ntrue\n"
// exit = 0
//
// The two sides, measured against each other rather than in sequence: a reader's
// guard is a count, so two readers hold at once and both read 7, and `try_write`
// reports the readers instead of taking a writer's word over them. A lock whose
// reader is not counted — or whose guard gives the count back when it is made
// rather than when its binding ends — reads `false` on the second line.
//
// The name is the promotion's record: this file refused `RwLock::read` by name until
// the two sides were built, and `compiler/corpus/promotions.tsv` carries the line
// that says so. rustc prints the two lines in `stdout`.
// ---
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7i64);
    let first = cell.read().unwrap();
    let second = cell.read().unwrap();
    println!("{} {}", *first, *second);
    println!("{}", cell.try_write().is_err());
}
