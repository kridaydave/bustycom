// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// `alloc::sync` is where rustc declares `Arc`, and `std::sync::Arc` is its re-export.
// This build declares it in `std`, so the direction is the reverse and the name a crate
// writes binds the one `Arc` there is -- a `pub use`, not a second model.
// ---
extern crate alloc;
use alloc::sync::Arc;

fn main() {
    let shared = Arc::new(21i64);
    let second = Arc::clone(&shared);
    println!("{}", *second * 2);
}
