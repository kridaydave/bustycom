// kind = "pass"
// stdout = "self\nSelf\ncrate\n{}u8\n7u8\naxb\n"
// exit = 0
//
// Two expansions that real crates write and this build used to refuse. `stringify!`
// prints its tokens, and its argument need not be an expression — `syn` writes
// `stringify!(self)` over the keyword set, which was a parse error before the
// expansion ran. `concat!` folds a `stringify!` argument the same way it folds a
// literal, and a format argument that is a whole literal macro folds too, which is
// how `proc-macro2` writes every suffixed-literal constructor:
// `format!(concat!("{}", stringify!($kind)), n)`. Every line is what rustc prints.
// ---
struct Counter {
    value: u8,
}

impl Counter {
    fn keyword_name(&self) -> &'static str {
        stringify!(self)
    }
}

fn main() {
    let c = Counter { value: 1 };
    println!("{}", c.keyword_name());
    println!("{}", stringify!(Self));
    println!("{}", stringify!(crate));
    println!("{}", concat!("{}", stringify!(u8)));
    println!("{}", format!(concat!("{}", stringify!(u8)), 7u8));
    println!("{}", format!(concat!("a", stringify!(x), "b")));
}
