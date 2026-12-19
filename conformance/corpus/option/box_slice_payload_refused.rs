// kind = "refuse"
// code = "BUSTY002"
// phrase = "an `Option` of `Box<[u8]>`"
// stdout = "true\n"
// exit = 0
//
// The unrepresentable neighbour of `Option<Box<T>>`: a boxed *slice* is an address
// beside a length, so an `Option` of one is not the one-word payload a box of a
// sized type is. Laying it out in the slot that payload sizes would keep the
// address and drop the length — a two-word value read out of one word, which is the
// undeclared-type-laid-out-as-zero-bytes class this build has been bitten by before.
//
// So it refuses by name, at the `Option`, with the two-word box as the payload it
// names. The three shapes that reach here are the ones rustc also spells with two
// words: `Box<[T]>`, `Box<str>` and a box of a type with no size (`Box<CStr>`). The
// accepted payload is the box this build can hold whole: `Option<Box<u32>>` in
// `box_payload_refused.rs`, and the generic parameter of syn's `Punctuated<T, P>` in
// `punctuated_last_of_a_parameter.rs`.
// ---
fn main() {
    let a: Option<Box<[u8]>> = Some(Box::new([1u8, 2u8]));
    println!("{}", a.is_some());
}
