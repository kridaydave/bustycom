// A `match` arm a transcriber writes binds its names unrenamed here, so a call
// whose own tokens write that name would capture it — rustc's hygiene keeps them
// apart. Refused by name rather than resolved to the wrong one.
macro_rules! peek {
    ($e:expr, $body:expr) => { match $e { Slot::Filled(value) => $body, Slot::Empty => 0 } };
}
enum Slot { Filled(i64), Empty }
fn main() {
    let value = 3;
    println!("{}", peek!(Slot::Filled(1), value));
}
