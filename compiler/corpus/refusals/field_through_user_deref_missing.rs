// A field that exists on no level of the chain is rustc's `E0609` on the
// wrapper itself, not a silent walk: `Deref` lends the target's fields and
// cannot invent one, so the name the sentence reports is the type the program
// wrote `y` on.
struct S {
    x: i64,
}

struct W(S);

impl std::ops::Deref for W {
    type Target = S;
    fn deref(&self) -> &S {
        &self.0
    }
}

fn main() {
    let w = W(S { x: 5 });
    println!("{}", w.y);
}
