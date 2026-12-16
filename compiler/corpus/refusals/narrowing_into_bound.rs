// The conversion matrix has one direction: an integer converts into a type every
// value of it fits in, never into a narrower one. `u64` into `u32` is therefore
// not a `From` pair, and a bound that asks for it is unsatisfied — rustc's E0277,
// which it states as the `From<u64>` the `Into` is read backwards from.
fn narrow<T: Into<u32>>(value: T) -> u32 {
    value.into()
}

fn main() {
    let wide: u64 = 300;
    println!("{}", narrow(wide));
}
