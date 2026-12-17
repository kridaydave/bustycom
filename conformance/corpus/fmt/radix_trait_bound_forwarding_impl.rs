// kind = "pass"
// stdout = "377\n7777\n"
// exit = 0
//
// The four radix traits as a **bound on an `impl` header**, which is the shape that
// gated `quote`: `impl<T: IdentFragment + fmt::Octal> fmt::Octal for
// IdentFragmentAdapter<T>` forwards to the wrapped value's own row. Each impl here
// states the one bound its body needs, so the trait's member is found on the
// parameter and not on the adapter.
//
// The two lines come out of the `Display` forward, so the value reaches the digit
// loop through two impls: the adapter's `Octal` at `u32` and at `i64`.
//
// Before this the four names did not exist: `impl fmt::Octal for …` was refused with
// "`fmt` ships as a module and `Octal` is not built in it yet", and the trait's own
// path was `E0405`.
// ---
use std::fmt;

struct Adapter<T>(T);

impl<T: fmt::Octal> fmt::Octal for Adapter<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Octal::fmt(&self.0, f)
    }
}

impl<T: fmt::LowerHex> fmt::LowerHex for Adapter<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::LowerHex::fmt(&self.0, f)
    }
}

impl<T: fmt::UpperHex> fmt::UpperHex for Adapter<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::UpperHex::fmt(&self.0, f)
    }
}

impl<T: fmt::Binary> fmt::Binary for Adapter<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Binary::fmt(&self.0, f)
    }
}

impl<T: fmt::Octal> fmt::Display for Adapter<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Octal::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", Adapter(255u32));
    println!("{}", Adapter(4095i64));
}
