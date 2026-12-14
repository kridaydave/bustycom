// kind = "pass"
// stdout = "true false 9\napple\n"
// exit = 0
//
// A comparison of two by-value type parameters borrows both, which is rustc's
// `PartialOrd::lt(&a, &b)`: the same parameter may be read by a second
// comparison, and it may be returned after one. Before this, either shape was
// `E0382` — a parameter with no `Copy` was counted as moved by the first
// comparison it appeared in, which is why `core::cmp::min` had no body this
// build could write.
//
// The three lines are the three readings the rule owes: two comparisons over the
// same pair, the same parameter compared against itself, and a comparison whose
// result outlives the arguments.
// ---
fn twice<T: Ord>(a: T, b: T) -> (bool, bool) {
    let one = a < b;
    let two = b < a;
    (one, two)
}

fn self_like<T: Ord>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

fn main() {
    let (one, two) = twice(1u8, 2u8);
    let same = self_like(9u8, 9u8);
    let lesser = self_like("pear", "apple");
    println!("{} {} {}", one, two, same);
    println!("{}", lesser);
}
