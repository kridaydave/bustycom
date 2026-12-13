// kind = "pass"
// stdout = "ee 1\n"
// exit = 0
//
// A range over owned bounds. `range` takes its ends by value, so `lo` and `hi`
// are **moved** into the call — a use of `lo` afterwards is `E0382`, which
// `std_btreeset_range_moved_bound` pins — and a table of `String` keys owns what
// it is given. The walk therefore owes the two bound buffers back when it ends,
// the same way `remove` owes the key it takes out; before that, they were the
// one path where a set of `String` still leaked.
//
// Valgrind's leak summary on this program, before the bounds were released:
// 4 bytes in 2 blocks definitely lost (the two two-byte bound buffers). After:
// 0 bytes in use at exit, 0 errors — and the
// same program with `&str` bounds on a `&str` set reads 0 both ways, because a
// borrow was never the table's to give back.
//
// The break path is the same exit: a `break` in the body still releases the
// bounds (measured, 0 bytes at exit). A `return` out of the body leaves them,
// which is the general gap this build has for a value owned by an expression
// rather than by a binding.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<String> = BTreeSet::new();
    s.insert("bb".to_string());
    s.insert("cc".to_string());
    s.insert("ee".to_string());
    let lo = "dd".to_string();
    let hi = "ff".to_string();
    let mut seen = 0;
    for w in s.range(lo..hi) {
        print!("{w} ");
        seen += 1;
    }
    println!("{}", seen);
}
