// The field a `Deref` hands back is lent, not given: reading an owning field out
// of the target by value would leave the wrapper and the new binding holding one
// buffer, which is rustc's `E0507` at the field.
struct S {
    name: String,
}

struct W(S);

impl std::ops::Deref for W {
    type Target = S;
    fn deref(&self) -> &S {
        &self.0
    }
}

fn main() {
    let w = W(S { name: String::from("hi") });
    let s = w.name;
    println!("{}", s);
}
