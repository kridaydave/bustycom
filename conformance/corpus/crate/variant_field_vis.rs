// kind = "error"
// code = "E0449"
//
// A visibility qualifier on an enum variant's field: rustc forbids one (`E0449`),
// because a variant's fields are public by construction.
// ---
mod a {
    pub enum E {
        V(pub i32),
    }
}

fn main() {
    let e = a::E::V(1);
    println!("{}", match e { a::E::V(n) => n });
}
