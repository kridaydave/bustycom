// kind = "pass"
// stdout = "3 1 9\n2 8\n4 7\n2 9\n4 3\n6\n3 3\n3 9\n3 9\n3 6 7\n2 9\n"
// exit = 0
//
// `Box<[T; N]>` where a `Box<[T]>` is wanted is rustc's unsizing of an owning
// pointer, and this build refused every spelling of it at the annotation:
// `E0308 expected `Box<[u8]>`, found `Box<[u8; 3]>`` for `Box::from([1u8, 2, 3])`
// and the same at `Box::new`. `&[T; N]` into a `&[T]` already coerced, so the gap
// was the box and not the array: the reference arm built its slice from a place,
// and nothing looked through a box that already owns one block of `N` elements.
//
// The conversion allocates nothing and copies nothing. The address the box holds
// becomes the pair's data word and the array's own length its second, so one block
// still has one owner — the write into `a[1]` is here to make that visible: a
// conversion that copied the elements would leave the box and the slice over two
// blocks, and the value printed would be the copy's.
//
// Every position a coercion reaches is in this file: the annotation, a plain
// `Box::new`, a binding that moves its box into the slice, a struct field, a call
// argument, a tuple element and an assignment whose value is a boxed array — the
// last two are positions where no `coerce` call runs on its own, so a value that
// kept its own type there was stored as the one-word box in a two-word place and
// the length read back was whatever word followed the address. The closing
// `Box::from(&arr[..])` is a boxed slice that was already one beside all of them.
//
// The pair is read rather than trusted: a borrow of the coerced box as a `&[u8]`
// view, and a `Box<[u16]>` for an element width other than a byte.
//
// Two directions this build must keep refusing live beside it:
// `items/box_unsize_length_refused.rs` is an array of the wrong length into a
// fixed-size target, and `items/box_unsize_bound_refused.rs` is a `Box<dyn Trait>`
// whose source does not implement the trait.
// ---
struct Holder {
    bytes: Box<[u8]>,
}

fn takes(bytes: Box<[u8]>) -> usize {
    bytes.len()
}

fn main() {
    let mut a: Box<[u8]> = Box::from([1u8, 2, 3]);
    a[1] = 9;
    println!("{} {} {}", a.len(), a[0], a[1]);
    let b: Box<[u8]> = Box::new([7u8, 8]);
    println!("{} {}", b.len(), b[1]);
    let src = [4u8, 5, 6, 7];
    let c: Box<[u8]> = Box::new(src);
    println!("{} {}", c.len(), c[3]);
    let d = Box::new([8u8, 9]);
    let e: Box<[u8]> = d;
    println!("{} {}", e.len(), e[1]);
    let h = Holder { bytes: Box::new([1u8, 2, 3, 4]) };
    println!("{} {}", h.bytes.len(), h.bytes[2]);
    println!("{}", takes(Box::new([5u8; 6])));
    let arr = [1u8, 2, 3];
    let f: Box<[u8]> = Box::from(&arr[..]);
    println!("{} {}", f.len(), f[2]);
    let view: &[u8] = &a;
    println!("{} {}", view.len(), view[1]);
    let wide: Box<[u16]> = Box::new([9u16, 8, 7]);
    println!("{} {}", wide.len(), wide[0]);
    let pair: (Box<[u8]>, u8) = (Box::new([2u8, 4, 6]), 7);
    println!("{} {} {}", pair.0.len(), pair.0[2], pair.1);
    a = Box::new([9u8, 8]);
    println!("{} {}", a.len(), a[0]);
}
