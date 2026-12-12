// kind = "pass"
// stdout = "16 16\n16 16\n"
// exit = 0
//
// Two `repr` attributes on one item, which is what `libc` writes: `#[repr(C)]` on
// one line and `#[repr(align(128))]` on the next. `Attrs::get("repr")` answers the
// first of a path and only the first, so reading the alignment through it drops the
// second attribute without a word — 1/1 here where rustc answers 16/16.
//
// The second line is the other direction: `#[repr(C)]` followed by an `align` must
// not cost the field order. A `u8` beside an `i64` is 16 bytes at alignment 16 in
// both compilers — the `C` order with the `align(16)` floor on top — where a build
// that took only the width from the first attribute would answer 9/8.
// ---
#[repr(C)]
#[repr(align(16))]
struct Aligned {
    v: u8,
}

#[repr(C)]
#[repr(align(16))]
struct Wide {
    a: u8,
    b: i64,
}

fn main() {
    println!("{} {}", core::mem::size_of::<Aligned>(), core::mem::align_of::<Aligned>());
    println!("{} {}", core::mem::size_of::<Wide>(), core::mem::align_of::<Wide>());
}
