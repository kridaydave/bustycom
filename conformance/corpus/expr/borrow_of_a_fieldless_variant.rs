// kind = "pass"
// stdout = "true\nfalse\ntrue\nFields\ntrue\n"
// exit = 0
//
// A borrow of a **fieldless variant**: csv 1.4.0's
// `fn should_trim_fields(&self) -> bool { self == &Trim::Fields || self == &Trim::All }`
// (`src/lib.rs:243`). `&Trim::Fields` is a value with a tag and no payload, so a
// slot nothing releases loses nothing — the same reading the build already gives a
// unit struct's own value, `let r = &Z;`. It is not zero-sized (the tag is a byte),
// which is why the unit-struct predicate did not answer it, and the borrow was
// refused as `a borrow of a temporary` on a program rustc promotes to `'static`.
// ---
#[derive(PartialEq, Debug)]
enum Trim {
    None,
    Fields,
    All,
}

impl Trim {
    fn should_trim_fields(&self) -> bool {
        self == &Trim::Fields || self == &Trim::All
    }

    fn named(&self) -> &Trim {
        let all = &Trim::All;
        if *self == Trim::None {
            all
        } else {
            self
        }
    }
}

fn main() {
    let fields = Trim::Fields;
    let none = Trim::None;
    let all = Trim::All;
    println!("{}", fields.should_trim_fields());
    println!("{}", none.should_trim_fields());
    println!("{}", all.should_trim_fields());
    println!("{:?}", fields.named());
    println!("{}", none.named() == &Trim::All);
}
