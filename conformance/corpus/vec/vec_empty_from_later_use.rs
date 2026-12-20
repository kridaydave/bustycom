// kind = "pass"
// stdout = "[1]\n1 [7]\n[1]\n1 \n1 1\n"
// exit = 0
// ---
//
// `let mut v = vec![];` names no element, and rustc settles one from a later use in
// the body: `v.push(1u8)` makes it `Vec<u8>`. This build settled a statement at its
// own statement, so the empty literal had nothing to take an element from and was
// refused in every body — the wall clap_builder's `unroll_args_in_group` stops at.
//
// The shapes a caller writes: a suffixed `push`, an unsuffixed `push` (whose element
// falls back to `i32` after the body is walked, exactly as rustc's does), a
// `&mut Vec<u8>` argument, a `String` element read back out of the buffer, and a
// borrow annotated at the binding. The negative half is
// `errors/vec_empty_never_settled.rs` — a `vec![]` nothing settles is still `E0282` —
// and `errors/vec_empty_two_elements.rs` pins that one element is named once.
// ---
fn takes(v: &mut Vec<u8>) -> usize {
    v.push(7);
    v.len()
}

fn main() {
    let mut v = vec![];
    v.push(1u8);
    println!("{:?}", v);

    let mut w = vec![];
    let n = takes(&mut w);
    println!("{} {:?}", n, w);

    let mut z = vec![];
    z.push(1);
    println!("{:?}", z);

    let mut s = vec![];
    s.push(String::from("x"));
    for one in &s {
        print!("{} ", one.len());
    }
    println!();

    let mut t = vec![];
    t.push(3u8);
    let r: &Vec<u8> = &t;
    println!("{} {}", r.len(), t.len());
}
