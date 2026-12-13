// kind = "error"
// code = "E0507"
//
// A by-value receiver reached through a `&` is a copy when the referent is `Copy`
// — `items/receiver_copy_out_of_ref` pins that half — and a move of a value the
// caller still owns when it is not: `String` here. rustc's answer is E0507, and
// the copy that would answer this program instead is what the two half-cases
// exist to keep apart.
// ---
struct S {
    s: String,
}

impl S {
    fn eat(self) -> usize {
        self.s.len()
    }
}

fn through(x: &S) -> usize {
    x.eat()
}

fn main() {
    let v = S { s: String::from("ab") };
    println!("{}", through(&v));
}
