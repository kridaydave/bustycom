// kind = "error"
// code = "E0382"
//
// The other half of `std_btreeset_range_owned_bounds`: `range` takes its bounds
// by value, so the `String` bound is moved into the call and a later use of it
// is `E0382` in rustc. That move is what makes the bound buffer the range's to
// release rather than a temporary nothing owed — the case exists so the move is
// pinned, and a future model that borrowed the bound instead would have to
// change this row on purpose.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<String> = BTreeSet::new();
    s.insert("bb".to_string());
    let lo = "aa".to_string();
    let hi = "zz".to_string();
    for w in s.range(lo..hi) {
        println!("{w}");
    }
    println!("{}", lo);
}
