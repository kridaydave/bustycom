// kind = "error"
// code = "E0277"
//
// The negative half of a clause on a reference: `&'a T: Show` holds for no `T`
// this crate can pass, because no impl of `Show` names a reference, and the call
// that instantiates `T` at `i64` is where rustc says so.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

fn pick<'a, T>(value: &'a T) -> i64
where
    &'a T: Show,
{
    let _ = value;
    1
}

fn main() {
    let v = 5i64;
    println!("{}", pick(&v));
}
