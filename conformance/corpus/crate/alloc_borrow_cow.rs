// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// `alloc::borrow::Cow` is the `std::borrow::Cow` this build declares for `str`.
// The borrowed half answers `.as_ref()` without copying, which is the half a crate that
// writes `use alloc::borrow::Cow;` is asking for.
// ---
extern crate alloc;
use alloc::borrow::Cow;

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("plain");
    println!("{}", borrowed.as_ref().len());
}
