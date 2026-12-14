// kind = "pass"
// stdout = "5\n5\n"
// exit = 0
//
// `str` as a type *argument* to a parameter that relaxed `Sized`. A type
// parameter promises `Sized` unless it is written `?Sized`, so a bare `str` is a
// legal argument exactly at a relaxed slot and `E0277` everywhere else. Two
// shapes here: a user struct `Wrapper<'a, B: ?Sized>` instantiated at `str`, whose
// `&'a B` field reads back as the two-word `&str`; and serde's
// `CowStrDeserializer` field `value: Cow<'a, str>`, where `str` is the argument to
// the shipped `Cow<B: ?Sized>`. Before the fix both refused at resolve's `ty_of`
// `str` arm. The control is the print: a `str` that resolved to the wrong width
// would read the wrong length.
// ---
use std::borrow::Cow;

struct Wrapper<'a, B: ?Sized> {
    inner: &'a B,
}

impl<'a, B: ?Sized> Wrapper<'a, B> {
    fn get(&self) -> &B {
        self.inner
    }
}

struct Text<'a> {
    value: Cow<'a, str>,
}

fn main() {
    let s = "hello";
    let w: Wrapper<str> = Wrapper { inner: s };
    println!("{}", w.get().len());

    let t = Text { value: Cow::Borrowed("world") };
    println!("{}", t.value.as_ref().len());
}
