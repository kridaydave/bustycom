// kind = "error"
// code = "E0596"
//
// `as_ptr` and `as_mut_ptr` are one word each off the same receiver, and the
// difference between them is the mutability rustc's own signatures carry:
// `as_ptr(&self)` needs nothing, `as_mut_ptr(&mut self)` needs a writable place.
// A binding that is not `mut`, and a value behind a `&`, are the two shapes that
// are not one, and rustc's answer to both is E0596 rather than a statement that
// the method does not exist.
//
// This is the permissive direction that never shows up as a wrong answer: a
// build that answered the address anyway would compile a program rustc refuses,
// and the program would then write through a pointer it was never given.
// ---
fn main() {
    let numbers = vec![1u8, 2, 3];
    let pointer = numbers.as_mut_ptr();
    println!("{:?}", pointer);
}
