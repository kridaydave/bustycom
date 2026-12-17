// kind = "pass"
// stdout = "Ok(7)\n"
// exit = 0
//
// The serde_json spelling: an absolute path applied to arguments, where one
// argument is a fully-qualified associated type written through the implementing
// type. `::serde_core::__private::Result<V::Value, <Self as Deserializer<'de>>::Error>`
// is what `forward_to_deserialize_any!` expands to, and the absolute path is what
// made it unreadable.
// ---
trait Packed<'a> {
    type E;
}

struct N;

impl<'a> Packed<'a> for N {
    type E = u8;
}

fn seven<'a>(_n: &N) -> ::std::result::Result<u8, <N as Packed<'a>>::E> {
    Ok(7)
}

fn main() {
    println!("{:?}", seven(&N));
}
