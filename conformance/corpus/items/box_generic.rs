// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// This row was the refusal: `Box<T>` whose pointee is a generic argument, refused
// by name at `ty_of` because "monomorphisation would have to substitute inside a
// pointee row". It does — `Ty::Box` carries an interned pointee row that
// `subst_shape` and `subst_ty` both rewrite at an instantiation — so the program
// runs and `*b` reads the `5` back out of the allocation.
//
// It stays a single statement with a `Copy` pointee so the row is about the accept
// and nothing else: the owning instantiation, the field, the parameter and the
// borrowed parameter each have their own file, because each can break alone.
// ---
fn first<T>(value: T) -> Box<T> {
    Box::new(value)
}

fn main() {
    let b = first(5i64);
    println!("{}", *b);
}
