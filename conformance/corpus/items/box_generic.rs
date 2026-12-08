// kind = "refuse"
// code = "BUSTY002"
// stdout = "5\n"
// exit = 0
//
// `Box<T>` whose pointee is a generic argument: monomorphisation would have to
// substitute inside a pointee row, which this build does not do yet, so it is
// refused by name rather than lowered wrongly.
// ---
fn first<T>(value: T) -> Box<T> {
    Box::new(value)
}

fn main() {
    let b = first(5i64);
    println!("{}", *b);
}
