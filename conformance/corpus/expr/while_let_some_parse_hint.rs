// kind = "pass"
// stdout = "done\n"
// exit = 0
//
// a `Some(_)` pattern in a `while let` settles the generic return of the
// scrutinee call through `?`
// ---
fn parse<T: Default>(_x: u8) -> Result<T, ()> {
    Ok(T::default())
}
fn f(x: u8) -> Result<(), ()> {
    while let semi @ Some(_) = parse(x)? {
        let _s: Option<i32> = semi;
        break;
    }
    println!("done");
    Ok(())
}
fn main() {
    f(1).unwrap();
}
