// A key this build cannot hash is refused where the map is made, not where it is
// first used: rustc accepts the map and refuses the first `insert` (`E0599`, no
// `Hash`), so this code is this compiler's own and is a named divergence.
// A key this build cannot hash, on a key rustc's own `Hash` receives: a struct
// key is rustc's E0599 (`Hash`/`Eq` unsatisfied) unless the struct implements
// both, so the fixture is a tuple, which derives both and which rustc hashes.
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<(u8, u8), i64> = HashMap::new();
    m.insert((1, 2), 3);
    println!("{}", m.len());
}
