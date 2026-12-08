// kind = "error"
// code = "E0220"
//
// `T::Nope` where the parameter's bound declares no associated type of that name.
// ---
trait Sealed {
    fn write(self) -> i64;
}

fn broken<T: Sealed>(x: T) -> T::Nope {
    x.write();
    1
}

fn main() {
    println!("x");
}
