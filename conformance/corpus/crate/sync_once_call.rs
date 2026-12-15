// kind = "pass"
// stdout = "false\ninit\ntrue\n4\n"
// exit = 0
// ---
// `std::sync::Once::call_once` runs its closure once and remembers that it did.
//
// The second and third calls are handed closures that print, and neither line is in
// the expected output: a `Once` that ran its closure every time would print `again`
// and `closure`, and one that never ran it would lose `init`. `is_completed` reads
// the state word before and after, so a `Once` that counted calls instead of
// recording completion fails here too.
//
// The closure is a `fn` item and then a non-capturing `||` — the two shapes a
// `fn()` parameter accepts — because `call_once(&self, f: fn())` is how this build
// spells the bound rustc writes as `F: FnOnce()`; a closure that captures is a
// separate wall (`expected fn(), found {closure}`) and not what this case pins.
//
// `size_of` is rustc's 4: a state word, not a handle on a heap block. A `Once` that
// allocated would print 16 here while still running the closure once.
use std::sync::Once;
use std::mem::size_of;

fn init() {
    println!("init");
}

fn again() {
    println!("again");
}

fn main() {
    let once = Once::new();
    println!("{}", once.is_completed());
    once.call_once(init);
    once.call_once(again);
    once.call_once(|| println!("closure"));
    println!("{}", once.is_completed());
    println!("{}", size_of::<Once>());
}
