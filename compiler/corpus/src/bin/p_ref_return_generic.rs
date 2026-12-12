// A function that returns a reference to a **type parameter**: `fn id<T>(x: &T) ->
// &T`, `fn right_of<T>(p: &mut Pair<T>) -> &mut T`, and a method's `&self` borrow of
// a `T` field. This build checks no lifetimes, so what registration proves is the
// source rather than the borrow: the returned reference's pointee has to be one a
// reference parameter already names, and the body has to borrow from that parameter
// rather than from something it owns. Both mutabilities are here, and every write
// goes through the reference the callee handed back.

struct Wrap<T> {
    v: T,
}

impl<T> Wrap<T> {
    fn get(&self) -> &T {
        &self.v
    }

    fn get_mut(&mut self) -> &mut T {
        &mut self.v
    }

    // A borrow that becomes a binding first: the binding is a source exactly when
    // its initializer is one.
    fn through_binding(&self) -> &T {
        let r = &self.v;
        r
    }
}

struct Pair<T> {
    left: T,
    right: T,
}

fn id<T>(x: &T) -> &T {
    x
}

fn id_mut<T>(x: &mut T) -> &mut T {
    x
}

// The parameter is `&mut Pair<T>`, not `&mut T`: the returned pointee is reached
// through the pointee's own arguments, which is what the elision rule reads.
fn right_of<T>(p: &mut Pair<T>) -> &mut T {
    &mut p.right
}

fn main() {
    let mut w = Wrap { v: 4i32 };
    println!("{}", *w.get());
    *w.get_mut() = 9;
    println!("{}", *w.get_mut());
    println!("{}", *w.through_binding());
    let n = 5i64;
    println!("{}", *id(&n));
    let mut m = 6i64;
    *id_mut(&mut m) = 7;
    println!("{}", m);
    let mut p = Pair { left: 1i32, right: 2i32 };
    *right_of(&mut p) = 20;
    println!("{} {}", p.left, p.right);
    println!("{}", *id(&p.left));
}
