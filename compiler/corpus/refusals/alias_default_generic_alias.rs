// A default that applies another generic type alias: rustc expands it, this
// build refuses the nested substitution by name.
type Wrapped<T> = Result<T, u8>;

type Res<T, E = Wrapped<u8>> = Result<T, E>;

fn main() {
    let r: Res<i64> = Err(Err(7u8));
    match r {
        Ok(_) => println!("ok"),
        Err(_) => println!("err"),
    }
}
