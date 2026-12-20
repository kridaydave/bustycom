// A borrow of a **fieldless variant** — csv 1.4.0's
// `fn should_trim_fields(&self) -> bool { self == &Trim::Fields || self == &Trim::All }`
// (`src/lib.rs:243`). The value carries a tag and no payload, so a slot nothing
// releases loses nothing, which is the reading a unit struct's own value already
// takes; a tag is a byte, so the zero-sized predicate does not answer it.
//
// Beside it: the unit struct's value, a payload variant still built by value, and
// the same borrow written through a path an import brought into scope.

#[derive(PartialEq, Debug)]
enum Trim {
    None,
    Headers,
    Fields,
    All,
}

impl Trim {
    fn should_trim_fields(&self) -> bool {
        self == &Trim::Fields || self == &Trim::All
    }

    fn should_trim_headers(&self) -> bool {
        self == &Trim::Headers || self == &Trim::All
    }

    fn pick(&self) -> &Trim {
        let all = &Trim::All;
        if *self == Trim::None {
            all
        } else {
            self
        }
    }
}

#[derive(PartialEq, Debug)]
enum Shape {
    Dot,
    Box(i64),
}

pub struct Z;

fn main() {
    let fields = Trim::Fields;
    let headers = Trim::Headers;
    let none = Trim::None;
    let all = Trim::All;
    println!("{} {} {}", fields.should_trim_fields(), headers.should_trim_fields(), none.should_trim_fields());
    println!("{} {}", all.should_trim_headers(), fields.should_trim_headers());
    println!("{:?}", fields.pick());
    println!("{}", none.pick() == &Trim::All);

    let unit = &Z;
    let _ = unit;
    println!("unit borrowed");

    let shaped = Shape::Box(7);
    let other = Shape::Box(7);
    println!("{}", shaped == other);
    println!("{}", &shaped == &other);
}
