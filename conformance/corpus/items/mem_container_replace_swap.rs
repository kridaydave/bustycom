// kind = "pass"
// stdout = "alpha beta\nright left\n3 1 1 9\n1 6 2 4\n24 24\n24 24\n"
// exit = 0
// ---
// `mem::replace` and `mem::swap` through a `&mut String` and a `&mut Vec<u8>`.
//
// A reference to a container is `Ty::RefTo`, not `Ty::Adt`: the pointee is a
// builtin (`String` is three words, `Vec<T>` is three words) with no def row.
// The backend's `pointee_of` knew only `Ref`, `PrimRef`, `RawPtr`, `OptRef`,
// `Ptr` and `Box`, so a `&mut String` reached the value-move intrinsics as "not a
// reference" and the whole call was a `BUSTY001` codegen failure. The four lines
// below are the shapes those arms could not touch: a container whose bytes are a
// real 24-byte struct, moved whole. `size_of_val` reads the same pointee, so it
// is here for the same reason: the answer is the container's size, not zero.
use std::mem;

fn main() {
    let mut s = String::from("alpha");
    let old = mem::replace(&mut s, String::from("beta"));
    println!("{} {}", old, s);

    let mut a = String::from("left");
    let mut b = String::from("right");
    mem::swap(&mut a, &mut b);
    println!("{} {}", a, b);

    let mut v: Vec<u8> = vec![1, 2, 3];
    let oldv = mem::replace(&mut v, vec![9]);
    println!("{} {} {} {}", oldv.len(), oldv[0], v.len(), v[0]);

    let mut p: Vec<u8> = vec![4, 5];
    let mut q: Vec<u8> = vec![6];
    mem::swap(&mut p, &mut q);
    println!("{} {} {} {}", p.len(), p[0], q.len(), q[0]);

    let probe = String::from("bytes");
    println!("{} {}", mem::size_of_val(&probe), mem::size_of::<String>());
    let w: Vec<u32> = vec![7, 8, 9];
    println!("{} {}", mem::size_of_val(&w), mem::size_of::<Vec<u32>>());
}
