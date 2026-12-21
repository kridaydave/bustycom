// kind = "pass"
// stdout = "alpha alpha alpha alpha literal\n"
// exit = 0
//
// `String::from(x)` where the program declares `impl From<X> for String`. rustc
// resolves it through that impl, and this build answered `String::from` from its
// own constructor table alone, so every such call was `E0277 the trait bound
// `String: From<X>` is not satisfied` while `From::from(x)` and `x.into()` both
// compiled — the three spellings disagreed. clap_builder writes it inside its
// own conversions (`impl From<Str> for Vec<u8> { String::from(name).into() }`,
// `src/builder/str.rs:98`).
// ---
#[derive(Clone)]
pub struct C(String);

impl From<C> for String {
    fn from(name: C) -> String {
        name.0
    }
}

fn main() {
    let c = C(String::from("alpha"));
    let a = String::from(c.clone());
    let b = String::from(c.clone());
    let d: String = From::from(c.clone());
    let e: String = c.clone().into();
    let f = String::from("literal");
    println!("{} {} {} {} {}", a, b, d, e, f);
}
