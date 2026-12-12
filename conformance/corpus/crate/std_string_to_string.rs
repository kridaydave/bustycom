// kind = "pass"
// stdout = "text 4\n"
// exit = 0
//
// `std::string::ToString` is one name reached by two paths in rustc's library
// (`std::string` re-exports `alloc::string`); this build declared it under the
// alloc crate only, so the `std` spelling was refused rather than resolving to
// the trait it names.
// ---
use std::string::ToString;

fn main() {
    let owned: String = "text".to_string();
    println!("{} {}", owned, owned.len());
}
