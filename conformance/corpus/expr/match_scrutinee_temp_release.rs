// kind = "pass"
// stdout = "dropD 4\nafter arm 40\nafter let\nwild\ndropD 6\nend\ndropD 5\n"
// exit = 0
//
// A `match` on a value a call builds releases that value at the end of the
// statement, after the arms have run: a `match` on `make(4)` whose pattern binds
// only `_` prints `dropD 4` before `after arm 40`, and a wildcard arm on a
// temporary prints `dropD 6` before `end`. The `let` form
// beside them is the control that was already clean, and `dropD 5` last is the
// binding's own scope end.
//
// On master the two temporaries were never released — the `match` took the value
// into a temporary of its own and nothing dropped it — so this program printed
// neither `dropD 4` nor `dropD 6` and lost one byte per `String` buffer. The drop
// order, not the allocator, is what this row compares: each release prints once,
// and a second release of either temporary would print its line twice.
// ---
struct D(i64);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropD {}", self.0);
    }
}

struct Sink {
    name: String,
    inner: D,
}

fn make(n: i64) -> Sink {
    Sink { name: String::from("ab"), inner: D(n) }
}

fn main() {
    let t = match make(4) {
        Sink { name: _, inner: _ } => 40,
    };
    println!("after arm {}", t);
    let sink = make(5);
    let Sink { name: _, inner: _ } = sink;
    println!("after let");
    match make(6) {
        _ => println!("wild"),
    }
    println!("end");
}
