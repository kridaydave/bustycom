// kind = "pass"
// stdout = "3 2 pqr abc\n"
// exit = 0
//
// The `alloc` crate's surface, which is now spliced only for a crate that names
// something in it: `Layout` and `alloc::alloc`'s functions, `Cow`, `ToOwned`,
// `Borrow` and `ToString`. A `hello`-shaped crate names none of them and paid
// 195 lines and a paired 232 kB of page peak for the text; this case is what
// keeps the fragment from rotting, since eliding it turns every line below into
// a refusal (`std::borrow` ships as a module and `Cow` is not built in it yet).
// ---
use std::borrow::Cow;
use std::string::ToString;

fn main() {
    let owned = "abc".to_owned();
    let text: String = owned.to_string();
    let borrowed: Cow<str> = Cow::Borrowed("xy");
    let carrying: Cow<str> = Cow::Owned(String::from("pqr"));
    println!("{} {} {} {}", text.len(), borrowed.as_ref().len(), carrying.as_ref(), owned);
}
