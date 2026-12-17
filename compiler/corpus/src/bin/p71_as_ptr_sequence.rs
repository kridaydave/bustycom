// `str::as_ptr` and `Vec::as_ptr`: the address of a sequence's first element,
// read out of the same word a slice's fat pointer holds. A `&str` is a pointer
// to its bytes and their count, and a vector's buffer is the first of its three
// words, so each `as_ptr` is that data word — the address of what the sequence
// already owns, never a copy. The offsets below are what proves it: a subslice's
// pointer is the base plus the cut, a vector's element stride is its element's
// width, and the bytes read back through the pointer are the ones the text or
// the buffer holds.
use std::ptr;

fn tag() -> &'static str {
    "tag"
}

pub fn main() {
    let s = "hello world";
    let tail = &s[6..];
    println!("{}", tail.as_ptr() as usize - s.as_ptr() as usize);
    println!("{}", s.as_ptr() == s.as_bytes().as_ptr());
    println!("{}", unsafe { *s.as_ptr() });
    println!("{}", tag().as_ptr() as usize == tag().as_ptr() as usize);

    let mut v: Vec<u32> = Vec::new();
    v.push(7);
    v.push(9);
    v.push(11);
    println!("{}", unsafe { *v.as_ptr() });
    println!("{}", unsafe { *v.as_ptr().add(1) });
    println!("{}", unsafe { v.as_ptr().add(1) as usize - v.as_ptr() as usize });
    println!("{}", v.as_ptr() as usize % 4);
    unsafe { ptr::write(v.as_mut_ptr(), 42) };
    println!("{}", v[0]);

    let t = String::from("bytes");
    println!("{}", t.as_ptr() as usize == t.as_bytes().as_ptr() as usize);
    println!("{}", unsafe { *t.as_ptr() });
}
