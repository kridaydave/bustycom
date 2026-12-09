// Array lengths that are constant expressions: a module-level `const` read by its
// bare name, through its module and through `crate::`, const arithmetic over one
// (`N * 2`, `N - 1`), `size_of::<T>()` and `align_of::<T>()`, a `bool` comparison
// cast to `usize`, and the same lengths in a field type, a type annotation and a
// repeat expression.

mod limits {
    pub const MAX: usize = 3;
}

const PTR_BYTES: usize = core::mem::size_of::<usize>();
// What `semver` writes to pad a struct out to a word: 0 when the pointer already
// fills one, and the gap otherwise.
const TAIL_BYTES: usize = 8 * (PTR_BYTES < 8) as usize - PTR_BYTES * (PTR_BYTES < 8) as usize;
const N: usize = 2 + 3;
const DOUBLED: usize = N * 2;
const ALIGN: usize = core::mem::align_of::<u64>();

struct Sizes {
    tail: [u8; TAIL_BYTES],
    span: [u8; PTR_BYTES],
    wide: [u8; DOUBLED],
    shifted: [u8; N << 1],
    masked: [u8; N & 3],
    limits: [u16; limits::MAX],
    through_crate: [u8; crate::limits::MAX + 1],
    aligned: [u8; ALIGN],
}

fn main() {
    let sizes = Sizes {
        tail: [0; TAIL_BYTES],
        span: [1; PTR_BYTES],
        wide: [2; DOUBLED],
        shifted: [3; N << 1],
        masked: [4; N & 3],
        limits: [5; limits::MAX],
        through_crate: [6; crate::limits::MAX + 1],
        aligned: [7; ALIGN],
    };
    println!("{}", sizes.tail.len());
    println!("{}", sizes.span.len());
    println!("{}", sizes.wide.len());
    println!("{}", sizes.shifted.len());
    println!("{}", sizes.masked.len());
    println!("{}", sizes.limits.len());
    println!("{}", sizes.through_crate.len());
    println!("{}", sizes.aligned.len());

    // The same lengths in a type annotation and in a repeat expression.
    let annotated: [u8; DOUBLED] = [8; DOUBLED];
    println!("{}", annotated.len());
    let cast: [u8; (1 < 2) as usize + 1] = [9; (1 < 2) as usize + 1];
    println!("{}", cast.len());
    println!("{}", N as i64 - 5);
}
