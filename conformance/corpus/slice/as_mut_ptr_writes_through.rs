// kind = "pass"
// stdout = "[1, 9, 3, 4]\nHey\n[7, 7, 7]\ntrue\n"
// exit = 0
//
// `as_mut_ptr` is the buffer word behind a **writable** binding, and the write
// through it has to land in the value the program still owns — so the lines here
// are read back from the vector, the string and a filled buffer rather than from
// the pointer. The last line is the identity the two spellings share: `as_ptr` and
// `as_mut_ptr` are one word, and only the mutability the receiver had to have
// differs.
//
// The two refusals this surface owes are `errors/as_mut_ptr_on_a_shared_binding.rs`
// (a `Vec` bound without `mut`) and `errors/as_mut_ptr_on_a_shared_str.rs` (a
// `&str`, whose text is somebody else's): rustc's E0596 both times, because the
// address there is a pointer the program was never given.
// ---
fn main() {
    let mut numbers = vec![1u8, 2, 3, 4];
    let pointer = numbers.as_mut_ptr();
    unsafe {
        *pointer.add(1) = 9;
    }
    println!("{:?}", numbers);

    let mut text = String::from("hey");
    let first = text.as_mut_ptr();
    unsafe {
        *first = b'H';
    }
    println!("{}", text);

    let mut filled = vec![0u8; 3];
    let writable = filled.as_mut_ptr();
    let mut i = 0usize;
    while i < filled.len() {
        unsafe {
            *writable.add(i) = 7;
        }
        i += 1;
    }
    println!("{:?}", filled);
    println!("{}", filled.as_ptr() == filled.as_mut_ptr());
}
