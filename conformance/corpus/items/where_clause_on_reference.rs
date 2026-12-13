// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A `where` clause whose subject is a reference to a parameter. The lifetime is
// written because a `where` clause has no elision context: `where &T: Clone` is
// rustc's E0637, and this build refuses that spelling by name rather than reading
// it as `&'static T`.
// ---
fn pick<'a, T>(value: &'a T) -> i64
where
    &'a T: Clone,
{
    let again = value.clone();
    let _ = again;
    5
}

fn main() {
    let v = 5i64;
    println!("{}", pick(&v));
}
