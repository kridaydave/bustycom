// kind = "pass"
// stdout = "40\n4\n7\n99\n121\n"
// exit = 0
//
// A sequence read through a reference. rustc autoderefs the receiver, so
// `v.as_ptr()` with `v: &Vec<u32>` answers the *block's* first word — never the
// address of the slot holding the reference to it. The stride line is what tells
// the two apart: a pointer into the reference itself is four bytes wide, so
// `add(1)` cannot land on the second element. The other three are the same deref
// on the sequences this build can put behind a reference — a `&mut Vec<u8>` whose
// write lands where the vector then indexes, a `&String`'s bytes, and a `&&str`'s.
//
// The address is never printed: a block's address is the allocator's business.
// rustc prints the same five answers.
// ---
fn first_and_last(v: &Vec<u32>) -> usize {
    let p = v.as_ptr();
    unsafe { (*p as usize) + (*p.add(2) as usize) }
}

fn overwrite(v: &mut Vec<u8>) {
    let p = v.as_mut_ptr();
    unsafe { *p.add(1) = 7 };
}

fn byte_at(s: &String, i: usize) -> u8 {
    unsafe { *s.as_ptr().add(i) }
}

fn second_of_inner(s: &&str) -> u8 {
    unsafe { *s.as_ptr().add(1) }
}

fn main() {
    let w: Vec<u32> = vec![10, 20, 30];
    println!("{}", first_and_last(&w));
    println!("{}", unsafe { w.as_ptr().add(1) as usize - w.as_ptr() as usize });
    let mut v: Vec<u8> = vec![1, 2, 3];
    overwrite(&mut v);
    println!("{}", v[1]);
    let t = String::from("abc");
    println!("{}", byte_at(&t, 2));
    println!("{}", second_of_inner(&"xyz"));
}
