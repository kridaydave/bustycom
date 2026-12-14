// kind = "refuse"
// code = "BUSTY002"
// phrase = "a trait `impl` for Box<{type parameter}>"
// stdout = "4\n"
// exit = 0
//
// `impl<T> Show for Box<T>` — serde's own `impl<T> Serialize for Box<T> where T:
// ?Sized + Serialize`. The header resolves now that a `Box` may have a generic
// pointee, and a *method call* on the box has no descriptor this build can key: the
// head of the self type is the language's `Box`, not a declared type, so no call
// settles the block. Left unrefused it reached the backend and left the program with
// an internal error instead of a named surface; refused at the header, with the same
// sentence `impl<T> Trait for Vec<T>` gets.
//
// The size of this surface is why it is a refusal and not a silent accept: a call
// would have to build a receiver descriptor for the box's own address beside the
// pointee's methods, which is the next unit, not this one.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

impl<T> Show for Box<T>
where
    T: ?Sized + Show,
{
    fn show(&self) -> i64 {
        (**self).show()
    }
}

fn main() {
    let b = Box::new(4i64);
    println!("{}", b.show());
}
