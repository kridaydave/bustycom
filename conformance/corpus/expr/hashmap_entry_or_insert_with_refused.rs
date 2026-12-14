// kind = "refuse"
// code = "BUSTY002"
// stdout = "15\n"
// exit = 0
// phrase = "an `Entry` method this build does not implement (`or_insert_with`)"
//
// `or_insert_with` is the same shape as `or_insert` with a default the caller builds
// only when the key is absent, and this build has no lazily-evaluated default: the
// closure would have to be a value the runtime may or may not call. It refuses by
// name, which is the point of the row — a method with a default that *is* answered is
// the shape that answers the argument on a key the table already holds, and a build
// system reads a named refusal as a gap while a wrong number arrives as a result.
// `or_default` refuses the same way on a map whose value has a default.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the method and never reaches them, which is what a `refuse` case records.
// ---
use std::collections::HashMap;

fn main() {
    let mut map: HashMap<i64, i64> = HashMap::new();
    map.insert(1, 15);
    let slot = map.entry(1).or_insert_with(|| 99);
    println!("{}", *slot);
}
