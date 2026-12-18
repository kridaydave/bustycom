// kind = "pass"
// stdout = "true 7\nfalse 3\n"
// exit = 0
//
// `fmt::Display::fmt(self, f)` where `self` is already the `&bool` the trait
// declares. `quote` writes this once per primitive — `ident_fragment.rs:76-88`
// forwards `bool`, `str`, `String`, `char`, `u8` … `usize` to `Display::fmt` — and the
// build answered `E0308: expected `bool`, found `&bool``, because the value it printed
// was the argument rather than what the argument points at.
//
// The rule the two spellings share: a forwarding call prints the pointee of its
// first argument. `Display::fmt(&v, f)` writes the `&` and the argument's own kind
// says so; `Display::fmt(self, f)` inside a `&self` method writes it in the
// declaration, and the argument's type is already the reference.
// ---
use std::fmt;

trait Frag {
    fn show(&self, f: &mut fmt::Formatter) -> fmt::Result;
}

// The forwarding shape `quote` writes: a local trait for a primitive, whose method
// hands the receiver straight to `Display::fmt`.
macro_rules! forward {
    ($($ty:ty),*) => {
        $(
            impl Frag for $ty {
                fn show(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    fmt::Display::fmt(self, f)
                }
            }
        )*
    };
}

forward!(bool, u8, u16, char, str, String);

struct Show<T>(T);

impl<T: Frag> fmt::Display for Show<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.show(f)
    }
}

fn main() {
    println!("{} {}", Show(true), Show(7u8));
    println!("{} {}", Show(false), Show(3u16));
}
