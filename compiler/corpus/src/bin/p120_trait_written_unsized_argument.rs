// A trait's written argument may name a type with no size when the declaration
// relaxes that parameter. `AsRef<T: ?Sized>` is the shape every text and byte
// crate writes: `AsRef::<[u8]>::as_ref(&s)` writes the argument on the *trait*,
// and rustc reads it as `<S as AsRef<[u8]>>::as_ref` — the same body `s.as_ref()`
// reaches by inference.
//
// The list is the declaration's, not the method's, so the parameter it is
// measured against is the one that wrote `?Sized`; measured against the method's
// own (empty) list, this program was refused with `E0277 the size for values of
// type `[u8]` cannot be known at compilation time: a call's type argument is
// `Sized`` — a sentence about a promise the declaration never made.
//
// A type with two `AsRef` impls is decided by the written list alone, which is
// rustc's selection: `Text` answers `as_ref` as `&str` and as `&[u8]` depending
// on which instantiation the call names.

struct Bytes(Vec<u8>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

struct Text(String);

impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<[u8]> for Text {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

fn main() {
    let bytes = Bytes(vec![1, 2, 3]);
    println!("{}", AsRef::<[u8]>::as_ref(&bytes).len());
    println!("{}", AsRef::<[u8]>::as_ref(&bytes)[1]);

    let text = Text(String::from("hey"));
    println!("{}", AsRef::<str>::as_ref(&text).len());
    println!("{}", AsRef::<[u8]>::as_ref(&text).len());
    println!("{}", AsRef::<[u8]>::as_ref(&text)[0]);
}
