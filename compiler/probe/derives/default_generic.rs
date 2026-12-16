// `Default` over a generic wrapper: the field's own default decides the wrapper's.
#[derive(Clone, Debug, Default)]
struct Wrap<T> {
    value: T,
    times: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Flag {
    set: bool,
    label: String,
}
fn main() {
    let zeroed: Wrap<i32> = Wrap::default();
    println!("{:?}", zeroed);
    let flagged: Wrap<Flag> = Wrap::default();
    println!("{:?}", flagged);
    let given = Wrap { value: 5, times: 2 };
    println!("{:?}", given.clone());
    println!("{} {} {}", zeroed.times, flagged.times, given.value);
}
