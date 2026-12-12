// A parameter with no default written after one that has one: rustc's own error,
// `generic parameters with a default must be trailing`, which this build reports
// as a refusal rather than reading the positions out of order.
type R<T = u8, E> = (T, E);

fn main() {}
