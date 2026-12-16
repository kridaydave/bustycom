// `&mut *p` for `p: *const T` is rustc's E0596: the pointee sits behind a shared
// pointer. A `&mut` promises a place to write, and this build refuses it by name
// rather than taking the word of a pointer that may not write one.
fn main() {
    let value = 7i32;
    let pointer: *const i32 = &value;
    unsafe {
        let target: &mut i32 = &mut *pointer;
        *target = 9;
        println!("{}", *target);
    }
}
