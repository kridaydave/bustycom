// kind = "pass"
// stdout = "gone\n"
// exit = 0
//
// The unsizing coercion where the payload has **no bytes**: `Gone` is a unit
// struct, so an `Arc<dyn T>`'s block holds the two counts and nothing else. A
// backend that writes the payload into the block unconditionally emits
// `store void 0` — a module `llc` refuses with `void type only allowed for
// function results` — and the `Arc` block for a `()`-shaped value is the counts
// alone, exactly as rustc's is.
//
// The destructor still runs: it is the table's slot 2, reached through the handle,
// which never names the concrete type. Verified under
// `valgrind --leak-check=full --error-exitcode=1`: exit 0.
// ---
use std::sync::Arc;

struct Gone;

impl Drop for Gone {
    fn drop(&mut self) {
        println!("gone");
    }
}

trait T {}

impl T for Gone {}

fn main() {
    let o: Arc<dyn T> = Arc::new(Gone);
    drop(o);
}
