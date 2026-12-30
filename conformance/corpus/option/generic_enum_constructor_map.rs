// kind = "pass"
// stdout = "5\n4\n"
// exit = 0
//
// A generic enum's tuple-variant constructor used as a function item carries a
// `?Sized` payload (`&T`). Its parameter comes from the position that receives
// the constructor (`Option::map` / `Result::map`), so the closure's argument is
// the `&str` the option holds rather than an open `&{generic}` a thin pointer
// would fit.
// ---
enum RefG<'a, T: ?Sized + 'static> {
    B(&'a T),
}

fn main() {
    let o: Option<&str> = Some("hello");
    match o.map(RefG::B) {
        Some(RefG::B(s)) => println!("{}", s.len()),
        None => println!("none"),
    }
    let r: Result<&str, ()> = Ok("word");
    match r.map(RefG::B) {
        Ok(RefG::B(s)) => println!("{}", s.len()),
        Err(_) => println!("err"),
    }
}
