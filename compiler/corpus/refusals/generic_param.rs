// A generic parameter needs monomorphisation, which this build does not do.
fn identity<T>(value: T) -> T {
    value
}

fn main() {
    println!("{}", identity(1));
}
