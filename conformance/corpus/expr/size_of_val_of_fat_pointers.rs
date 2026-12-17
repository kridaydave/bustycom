// kind = "pass"
// stdout = "4 1\n32 8\n3 1\n5 1\n4 4 16 8\n"
// exit = 0
//
// Every shape `size_of_val` and `align_of_val` answer, beside rustc's numbers: a
// `&[u8]`, a `&[Point]` whose element is eight-byte aligned, a `Vec` deref'd to
// its slice, a `str` — whose length is its byte count and whose alignment is one
// — and a plain sized value, where the answer is the constant `size_of` of the
// pointee. The last line is the shape that always worked, kept so a fix for the
// fat pointers cannot move it.
//
// The `?Sized` relaxation on both declarations is what lets `size_of_val(text)`
// name `str` at all; without it the call is `E0277` here and rustc's number never
// appears.
// ---
use core::mem::{align_of_val, size_of_val};

struct Point {
    x: u64,
    y: u64,
}

fn main() {
    let bytes: [u8; 4] = [1, 2, 3, 4];
    let view: &[u8] = &bytes;
    println!("{} {}", size_of_val(view), align_of_val(view));

    let points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
    let from_array: &[Point] = &points;
    println!("{} {}", size_of_val(from_array), align_of_val(from_array));

    let owned = Vec::from([1u8, 2, 3]);
    let from_vec: &[u8] = &owned;
    println!("{} {}", size_of_val(from_vec), align_of_val(from_vec));

    let text: &str = "hello";
    println!("{} {}", size_of_val(text), align_of_val(text));

    let x = 1u32;
    let point = Point { x: 1, y: 2 };
    println!(
        "{} {} {} {}",
        size_of_val(&x),
        align_of_val(&x),
        size_of_val(&point),
        align_of_val(&point)
    );
}
