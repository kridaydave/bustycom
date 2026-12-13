// `stringify!` over keywords, `concat!` folding a `stringify!` argument, and a
// `format!` whose format is that whole `concat!` — the three shapes `syn` and
// `proc-macro2` write. Every line is what rustc prints.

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
