// kind = "pass"
// stdout = "3 3 3 3 3 3 3 3 3 3 3 3 3 3\n9 7 5 3 9\n"
// exit = 0
// ---
// `&T` where a `*const T` is wanted, and `&mut T` where a `*mut T` is: rustc's
// reference-to-raw-pointer coercion. A reference is one word and so is a raw
// pointer, so the conversion is a retype and nothing is built.
//
// This build already compiled `read(&n)` — the borrow written at the call — and
// refused the same value once it had a binding (`let r: &u8 = &n; read(r)`), which
// is the shape proc-macro2's `fallback.rs` is written in: `ptr::read(&nodrop.inner)`
// inside `fn read<T>(src: *const T)`, where the callee's `T` is still open. The
// coercion is answered where a value meets its position's type, and the pointee is
// *unified* with the pointer's element rather than compared to it, so an open
// `*const {generic}` settles on what the reference points at.
//
// Every position a value is written in is here, because a coercion is a conversion
// and a set of positions: the argument twice, the annotation twice, an assignment,
// a struct field, a tuple element, an array element, a match arm, a block tail, a
// body's tail, a `return`, and the two `ptr::` intrinsics whose argument has no
// declared type at all — `ptr::read(&n)` and `ptr::write(&mut z, 5)` infer the
// pointee from the reference, so nothing asks them for a raw pointer.
//
// `&mut T` into a `*const T` position is the same coercion and is here. The
// direction that is not one — a shared borrow where a `*mut` is wanted — is
// `unsafe/raw_ptr_from_shared_refused.rs` beside this file.
//
// The `control` binding is the explicit cast, `&n as *const u8`, which compiled
// before this coercion existed and still does.
struct Holder {
    field: *const u8,
}

fn read(p: *const u8) -> u8 {
    unsafe { *p }
}

fn read_mut(p: *mut u8) -> u8 {
    unsafe { *p }
}

fn first_of<T>(p: *const T) -> *const T {
    p
}

fn tail_ref(x: &u8) -> *const u8 {
    x
}

fn early_ref(x: &u8) -> *const u8 {
    return x;
}

fn main() {
    let n: u8 = 3;
    let r: &u8 = &n;

    // An argument: the borrow written at the call, and the same value at a binding.
    let a = read(&n);
    let b = read(r);
    // An annotation: from a binding and from a borrow.
    let c: *const u8 = r;
    let d: *const u8 = &n;
    // An assignment.
    let mut e: *const u8 = &n;
    e = r;
    // A struct field, a tuple element and an array element.
    let h = Holder { field: r };
    let t: (*const u8,) = (r,);
    let arr: [*const u8; 2] = [r, &n];
    // A match arm and a block tail.
    let m: *const u8 = match 0 {
        _ => r,
    };
    let blk: *const u8 = {
        r
    };
    // A body's tail, and a `return`.
    let tail = tail_ref(r);
    let early = early_ref(r);
    // An open callee: `*const {generic}` meeting the reference's pointee.
    let g = first_of(r);
    // The control: the explicit cast, which never needed this coercion.
    let control = &n as *const u8;

    // The mutable twin, from a `&mut` binding, and a shared position filled by a
    // mutable borrow.
    let mut w: u8 = 9;
    let filled = {
        let rm: &mut u8 = &mut w;
        read_mut(rm)
    };
    let mut z: u8 = 7;
    let from_mut = read(&mut z);
    unsafe { std::ptr::write(&mut z, 5u8) };
    let gm = first_of(&mut z);
    let copied: u8 = unsafe { std::ptr::read(&n) };

    println!(
        "{} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        a,
        b,
        unsafe { *c },
        unsafe { *d },
        unsafe { *e },
        unsafe { *h.field },
        unsafe { *t.0 },
        unsafe { *arr[1] },
        unsafe { *m },
        unsafe { *blk },
        unsafe { *tail },
        unsafe { *early },
        unsafe { *g },
        unsafe { *control },
    );
    println!("{} {} {} {} {}", filled, from_mut, unsafe { *gm }, copied, w);
}
