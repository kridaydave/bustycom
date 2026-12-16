// kind = "pass"
// stdout = "alpha\nbetabeta\ngamma\ndelta\n"
// exit = 0
//
// `Display::fmt` over text, in the three spellings a program writes. rustc has
// `impl Display for str` and the blanket `impl<T: ?Sized + Display> Display for
// &T` over it, so `Display::fmt(x, f)` with `x: &str` is `str`'s impl and
// `Display::fmt(&x, f)` is the blanket delegating to it.
//
// The `&str` spelling was already answered. The other two were not, and neither
// was honest about it:
//
// - red on master's bustc with the *value* spelling at `&self.name` in `P::fmt`:
//     error[E0308]: mismatched types: expected `&&str`, found `&str`
//   — the receiver's own type was read as `Self`, so a `&self` method was asked
//   for a reference to a reference.
// - **accepted and wrong** for `Display::fmt(&borrowed, f)` in `Q::fmt`: the
//   subject `&str` (a reference *to* the text, so `&&str` at the call) shared one
//   head with `str` and reached `str`'s impl, whose receiver is the two words of
//   the text where this argument is one pointer. The program printed `alpha` for
//   `P` and nothing at all for `Q`'s first call.
//
// So each line of `Q` is one call whose answer differs from its neighbour, and a
// build that drops either write prints a line that is short by one word.
// ---
use std::fmt;

struct P {
    name: &'static str,
}

impl fmt::Display for P {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.name, f)
    }
}

struct Q<'a> {
    text: &'a str,
}

impl<'a> fmt::Display for Q<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let borrowed: &str = self.text;
        fmt::Display::fmt(borrowed, f)?;
        fmt::Display::fmt(&borrowed, f)
    }
}

fn main() {
    println!("{}", P { name: "alpha" });
    println!("{}", Q { text: "beta" });
    println!("{}", "gamma");
    let plain: &str = "delta";
    println!("{}", plain);
}
