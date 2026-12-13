// `Option` whose payload is a type parameter: this build's option carries a
// number, a bool, a struct or an enum, and an open parameter is none of them.
fn wrap<T: Copy>(value: T) -> Option<T> {
    Some(value)
}

fn main() {
    println!("{}", wrap(3u8).unwrap());
}
