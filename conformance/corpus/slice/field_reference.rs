// kind = "pass"
// stdout = "4 1\n"
// exit = 0
// ---
// `&s.v` where `v` is a number: the address of the field, dereferenced back to
// the value. The reference to a number is what `get`'s element is made of, and a
// borrow of a *binding* is a place, not a temporary.
struct Pair {
    a: u8,
    b: u8,
}

fn head(p: &Pair) -> u8 {
    *&p.a
}

fn main() {
    let p = Pair { a: 4, b: 5 };
    let flag = true;
    let r: &bool = &flag;
    println!("{} {}", head(&p), if *r { 1 } else { 0 });
}
