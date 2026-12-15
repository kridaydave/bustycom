// kind = "pass"
// stdout = "60\n30\n"
// exit = 0
//
// A raw pointer as a *sequence* element: `Vec<*const i32>` and `[*const i32; 2]`.
// Both were `BUSTY002` before the element row existed — "a vector of `*const i32`"
// and "an array of `*const i32`" — because an element was a number, a bool, a char,
// a `&str`, a struct or an enum and a pointer had no slot. One word, no release, and
// the pointee travels beside the element as the row it already had.
// ---
fn main() {
    let words = [10i32, 20, 30];
    let mut ptrs: Vec<*const i32> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        ptrs.push(&words[i] as *const i32);
        i += 1;
    }
    let mut total = 0i32;
    for p in ptrs.iter() {
        total += unsafe { **p };
    }
    println!("{}", total);
    let a: *const i32 = &words[0] as *const i32;
    let b: *const i32 = &words[2] as *const i32;
    let pair: [*const i32; 2] = [a, b];
    println!("{}", unsafe { *pair[1] });
}
