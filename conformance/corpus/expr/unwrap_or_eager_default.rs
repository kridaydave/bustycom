// kind = "pass"
// stdout = "5\n7\n5\n7\nhits 4\n"
// exit = 0
// ---
// The default is an argument, not a body: rustc evaluates it at the call and
// throws the value away when the payload is there. The counter proves the call
// ran on the `Ok`/`Some` path too, and the payload still won. `unwrap_or_else`
// is the lazy spelling, and this case is why the two are different methods.
struct Counter {
    hits: usize,
}

impl Counter {
    fn bump(&mut self) -> i64 {
        self.hits = self.hits + 1;
        7
    }
}

fn main() {
    let mut c = Counter { hits: 0 };
    let ok: Result<i64, &str> = Ok(5);
    let err: Result<i64, &str> = Err("no");
    println!("{}", ok.unwrap_or(c.bump()));
    println!("{}", err.unwrap_or(c.bump()));
    let some: Option<i64> = Some(5);
    let none: Option<i64> = None;
    println!("{}", some.unwrap_or(c.bump()));
    println!("{}", none.unwrap_or(c.bump()));
    println!("hits {}", c.hits);
}
