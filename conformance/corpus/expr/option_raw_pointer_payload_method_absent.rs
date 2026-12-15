// kind = "error"
// code = "E0599"
//
// The same call as `expr/option_raw_pointer_payload_method.rs` with no `Pointer`
// trait anywhere: a payload that keeps its `*const u8` spelling must still not
// make an undeclared method resolve. rustc: `no method named `distance` found
// for raw pointer `*const u8``. Without this pair a fix that resolved every call
// would read green on the case beside it.
// ---
fn first_byte(hay: &[u8], want: u8) -> Option<*const u8> {
    let mut i = 0;
    while i < hay.len() {
        if hay[i] == want {
            return Some(hay.as_ptr().wrapping_add(i));
        }
        i += 1;
    }
    None
}

fn main() {
    let hay = [7u8, 2, 9];
    let found = first_byte(&hay, 2).unwrap();
    println!("{}", found.distance(hay.as_ptr()));
}
