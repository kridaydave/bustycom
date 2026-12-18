// kind = "pass"
// stdout = "marked 9\n"
// exit = 0
//
// A `#[derive]` on a type whose parameter carries a bound. rustc's expansion copies
// the declaration's generics onto the impl — `impl<T: Frag + Clone> Clone for
// Adapter<T>` — because an impl header is checked for well-formedness against the
// type it is for, and `impl<T: Clone> Clone for Adapter<T>` over `struct Adapter<T:
// Frag>` is `E0277: the trait bound `T: Frag` is not satisfied`.
//
// The build wrote every parameter as `<name>: <the derived trait>` and dropped what
// the declaration said, so the derive refused on a program rustc compiles.
// `quote`'s `IdentFragmentAdapter<T: IdentFragment>` (`runtime.rs:468`) is this
// shape, with the bound written in the parameter list; the `where` spelling beside it
// is the same promise and is carried the same way.
// ---
trait Frag {
    fn mark(&self) -> u8;
}

impl Frag for u8 {
    fn mark(&self) -> u8 {
        *self
    }
}

#[derive(Clone)]
struct Adapter<T: Frag>(T);

#[derive(Clone)]
struct WhereAdapter<T>(T)
where
    T: Frag;

fn doubled<T: Frag + Clone>(value: Adapter<T>) -> usize {
    let copy = value.clone();
    let _again = value;
    usize::from(copy.0.mark())
}

fn main() {
    let a = Adapter(9u8);
    let w = WhereAdapter(9u8);
    let n = doubled(a) + usize::from(w.clone().0.mark()) - usize::from(w.0.mark());
    println!("marked {}", n);
}
