// kind = "refuse"
// stdout = "inner err 7\n"
// exit = 0
// code = "BUSTY002"
// ---
//
// A default that is an application of another *generic* type alias
// (`E = Wrapped<u8>`). rustc expands the inner alias and the program runs; this
// build refuses it by name, because expanding one alias inside another's default
// is a substitution nested in a substitution that it does not compose.
type Wrapped<T> = Result<T, u8>;
type Res<T, E = Wrapped<u8>> = Result<T, E>;
fn main() {
    let r: Res<i64> = Err(Err(7u8));
    match r {
        Ok(_) => println!("ok"),
        Err(inner) => match inner {
            Ok(_) => println!("inner ok"),
            Err(code) => println!("inner err {}", code),
        },
    }
}
