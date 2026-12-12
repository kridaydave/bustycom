// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// `where Self: Sized` on a struct constrains the type being declared, which is
// not one of the parameters this build folds a bound into: refused by name rather
// than dropped, because a dropped bound accepts a declaration rustc judges.
// ---
struct S<T>
where
    Self: Sized,
{
    v: T,
}

fn main() {
    println!("{}", S { v: 1 }.v);
}
