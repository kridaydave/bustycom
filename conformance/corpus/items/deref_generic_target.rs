// kind = "pass"
// stdout = "11\n22\n"
// exit = 0
//
// A `Deref` whose `Target` is the type parameter — the shape `RefCell`'s guard
// `Ref<'_, T>` has. `*b` reads the target at the instantiation `Box2<i64>` names
// (`i64`, a `Copy` scalar the signature leaves as an open `&T`), and storing a `22`
// writes it through `DerefMut`. The value the program prints back proves the write
// landed in the wrapper's own field.
// ---
struct Box2<T> {
    v: T,
}

impl<T> std::ops::Deref for Box2<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.v
    }
}

impl<T> std::ops::DerefMut for Box2<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.v
    }
}

fn main() {
    let mut b = Box2 { v: 11i64 };
    println!("{}", *b);
    *b = 22i64;
    println!("{}", *b);
}
