// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// An `Option` whose payload owns a block: `Option<Box<u32>>` was a refusal once and
// is a program now. This case was the fence a raw pointer's element row was widened
// behind, and it still pins the same fence from the other side — the *payload* rows
// and the *element* rows are two lists, so widening one is a statement about the
// other that has to be made deliberately.
//
// It was made deliberately for a box of a sized type. The box is one address, so
// `Option<Box<T>>` is that address with `None` as the null word, `size_of` answers
// 8, and a `Some` releases the block where a `None` releases nothing — three facts
// the syn-shaped case beside this one (`punctuated_last_of_a_parameter.rs`) pins
// with the operations a parser actually performs on the field.
//
// The unrepresentable neighbour moved to a file of its own: `Option<Box<[u8]>>` is
// two words and refuses by name in `box_slice_payload_refused.rs`. That is the
// shape this case's old note was really about — a payload that a one-word slot
// would have to truncate — and it is the one a future widening must not swallow.
// ---
fn main() {
    let o: Option<Box<u32>> = Some(Box::new(5));
    match o {
        Some(b) => println!("{}", *b),
        None => println!("none"),
    }
}
