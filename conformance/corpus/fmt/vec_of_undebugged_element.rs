// kind = "error"
// code = "E0277"
//
// A sequence element with no `Debug` on it. The payload printer asks for the
// impl and, finding none, answered `Err` — another `BUSTY001` on a program whose
// answer is rustc's E0277. The checker asks now, so the diagnostic names the
// type the program wrote.
// ---
struct Plain {
    a: i64,
}

fn main() {
    let v = vec![Plain { a: 1 }];
    println!("{:?}", v);
}
