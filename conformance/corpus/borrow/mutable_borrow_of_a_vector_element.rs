// kind = "pass"
// stdout = "9 8\n"
// exit = 0
//
// The same pair through a `Vec`, where the element's address is reached through the
// container's own word rather than the array's own storage. The borrow is the same
// `&mut v[i]` and the write has to land in the vector's buffer.
//
// rustc refuses the *overlapping* order of this shape — `let a = &mut v[0]; let b =
// &mut v[1]; *a = 1;` is `E0499` naming `v`, and `v[_]` is the name this build's
// refusal gives it — while the order here is a program and both compilers print
// `9 8`. The array spelling is `mutable_borrow_of_sequential_elements.rs`; this one
// exists because the vector's element address is reached through the container's own
// word, and the refusal must not widen over that path either.
// ---
fn main() {
    let mut v = vec![1u32, 2, 3];
    {
        let a = &mut v[0];
        *a = 9;
    }
    let b = &mut v[1];
    *b = 8;
    println!("{} {}", v[0], v[1]);
}
