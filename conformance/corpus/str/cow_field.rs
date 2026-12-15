// kind = "pass"
// stdout = "borrowed hi\n5\nhi\n"
// exit = 0
//
// `Cow<'a, str>` as a struct field is the shape a crate writes when it holds text
// that may or may not be owned — serde_core's `CowStrDeserializer { value: Cow<'a,
// str>, .. }` — and the field's own variant is what a `match` reads. The `&str` type
// argument at a `?Sized` slot is what makes the field nameable at all.
// ---
use std::borrow::Cow;

struct Holder<'a> {
    value: Cow<'a, str>,
}

fn main() {
    let h = Holder { value: Cow::Borrowed("hi") };
    match h.value {
        Cow::Borrowed(s) => println!("borrowed {}", s),
        Cow::Owned(s) => println!("owned {}", s.len()),
    }
    let o = Holder { value: Cow::Owned(String::from("hello")) };
    println!("{}", o.value.as_ref().len());
    let b = Holder { value: Cow::Borrowed("hi") };
    println!("{}", b.value);
}
