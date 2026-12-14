// `Option<T>` whose `T` is the enclosing function's own type parameter: the
// tag-and-payload shape with a slot the argument sizes, which is the question
// `refusals/option_type_parameter.rs` asked while a bare parameter was not a
// payload an option could hold.
//
// `sized` reads the slot at the call, so a template-sized one-word payload is
// the wrong answer for both widths: an `Option<u8>` is two bytes and an
// `Option<u128>` is 32.
fn wrap<T: Copy>(value: T) -> Option<T> {
    Some(value)
}

fn sized<T>(_: &T) -> usize {
    std::mem::size_of::<Option<T>>()
}

fn main() {
    println!("{}", wrap(3u8).unwrap());
    println!("{}", wrap(-4i64).unwrap());
    println!("{} {}", sized(&0u8), sized(&0u128));
}
