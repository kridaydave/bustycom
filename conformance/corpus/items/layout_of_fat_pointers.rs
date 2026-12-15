// kind = "pass"
// stdout = "16 16 16 16\n64\n4 5 3 5\n"
// exit = 0
// ---
// `size_of` of a pointer is the pointer's width, whatever it points at. rustc
// answers 16 for `&str`, `&[u8]`, `&dyn Trait` and `Box<str>` — two words each,
// a length or a vtable beside the address — and so does this build.
//
// The three `Fields` members are the four rows again, this time *constructed by
// coercion*: `&Point(9)` unsizes to `&dyn Measured`, `"hello"` is a `&str`,
// `b"abc"` unsizes to `&[u8]`, and `Box::from("world")` is a `Box<str>`. A build
// that laid a reference out at its pointee's width would print the wrong numbers
// here and read the wrong lengths on the last line.
use std::mem::size_of;

trait Measured {
    fn width(&self) -> usize;
}

struct Point(i32);

impl Measured for Point {
    fn width(&self) -> usize {
        4
    }
}

struct Fields {
    object: &'static dyn Measured,
    text: &'static str,
    bytes: &'static [u8],
    boxed: Box<str>,
}

fn main() {
    println!(
        "{} {} {} {}",
        size_of::<&str>(),
        size_of::<&[u8]>(),
        size_of::<&dyn Measured>(),
        size_of::<Box<str>>()
    );
    let fields = Fields {
        object: &Point(9),
        text: "hello",
        bytes: b"abc",
        boxed: Box::from("world"),
    };
    println!("{}", size_of::<Fields>());
    println!(
        "{} {} {} {}",
        fields.object.width(),
        fields.text.len(),
        fields.bytes.len(),
        fields.boxed.len()
    );
}
