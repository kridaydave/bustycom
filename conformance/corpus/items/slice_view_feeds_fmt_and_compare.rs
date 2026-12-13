// kind = "pass"
// stdout = "[1, 2, 3]\nfalse true\ntrue\nfalse\ntrue\ntrue\n"
// exit = 0
//
// A `&[u8]` return feeding `Debug` and comparison: the same two views compared for
// equality and inequality, a view compared with a view of a plain array taken through
// the free-function form, and a length read out of a returned view and printed with `{}`.
//
// `Display` is not here because rustc has none for `&[u8]`: `println!("{}", bytes)`
// is `E0277` there, and this build's `E0277` is the same answer. What a byte view is
// printed with is `{:?}`, which is what the first line is.
//
// A slice pair compares by the bytes it is made of — rustc's `PartialEq for [A]`,
// answered element by element, which for the integers, `bool` and `char` is the same
// byte walk a `&str` comparison is. An ordering is that walk read as a sign and is
// `slice_ordering.rs`'s case for the byte element; a slice of an element whose bytes
// are not the element (a float's `NaN`, a struct's own `PartialEq`) stays out.
// ---
struct Blob {
    head: [u8; 3],
}

impl Blob {
    fn as_bytes(&self) -> &[u8] {
        &self.head
    }
}

fn first(bytes: &[u8]) -> &[u8] {
    bytes
}

fn main() {
    let a = Blob { head: [1, 2, 3] };
    let b = Blob { head: [1, 2, 4] };
    let plain = [1u8, 2, 3];
    println!("{:?}", a.as_bytes());
    println!("{} {}", a.as_bytes() == b.as_bytes(), a.as_bytes() != b.as_bytes());
    println!("{}", a.as_bytes() == first(&plain));
    println!("{}", first(&plain) == b.as_bytes());
    println!("{}", a.as_bytes().len() == 3);
    let view = a.as_bytes();
    println!("{}", view == &plain[..]);
}
