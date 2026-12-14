// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// `impl<T> Show for Box<T>` — serde's own `impl<T> Serialize for Box<T> where T:
// ?Sized + Serialize`. It was the refusal this file used to carry: the header
// resolved once a `Box` could have a generic pointee, but a *method call* on the box
// had no descriptor — the head of the self type is the language's `Box`, not a
// declared type — so the block was refused at the header with the sentence
// `impl<T> Trait for Vec<T>` gets.
//
// It is a block a call settles now: the probe asks the box before its pointee
// (`b.show()` is `Box<i64>`'s own impl, not `i64`'s), the borrow the call takes is
// the box's, and the body's `(**self)` reaches the pointee at the instantiation the
// call named. `Box<T>` is keyed by its pointee row rather than by an element, which
// is what tells it apart from the containers this build still refuses.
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
