// kind = "pass"
// stdout = "5 9\n"
// exit = 0
//
// A supertrait's method written in the qualified form on a trait object:
// `Base::describe(object)` where `object: &dyn Top`. The trait named is not the
// object's own, so the call is answered by the object's table — which is flattened
// over the supertrait closure, so the row is there — rather than by an impl for
// `dyn Top`, which does not exist because `dyn Top` is an object and not a type an
// impl can be written for.
//
// The method spelling `object.describe()` already answered through the same table;
// this is the qualified spelling of one call. The `object.extra()` beside it is the
// object's own trait's method, so a build that answered only the qualified form
// because it had stopped seeing an object would fail on the second number instead.
// ---
trait Base {
    fn describe(&self) -> i64;
}
trait Top: Base {
    fn extra(&self) -> i64;
}
struct Nine;
impl Base for Nine {
    fn describe(&self) -> i64 { 5 }
}
impl Top for Nine {
    fn extra(&self) -> i64 { 9 }
}

fn main() {
    let nine = Nine;
    let object: &dyn Top = &nine;
    println!("{} {}", Base::describe(object), object.extra());
}
