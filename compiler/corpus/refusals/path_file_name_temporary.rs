// `Path::file_name` answers a view of the path's own text, so a receiver with no
// place of its own — `Path::new(..)` written where the call is — has nothing for
// the view to borrow, and the binding here outlives the temporary it would point
// into. rustc refuses the same shape with E0716, "temporary value dropped while
// borrowed"; this build checks no lifetimes, so the receiver with no place is
// refused where it is written.
use std::path::Path;

fn main() {
    let name = Path::new("a/b.txt").file_name();
    match name {
        Some(v) => println!("name={:?}", v),
        None => println!("name=<none>"),
    }
}
