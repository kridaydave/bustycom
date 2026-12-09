// kind = "pass"
// stdout = "0\n8\n10\n3\n"
// exit = 0
//
// An array length that is a constant expression: a module-level `const` read by
// its bare name and through `crate::`, arithmetic over one, `size_of::<T>()`, and
// a `bool` comparison cast to `usize`. The field type, the type annotation and the
// repeat expression all read the same constants.
// ---
mod limits {
    pub const MAX: usize = 3;
}

const PTR_BYTES: usize = core::mem::size_of::<usize>();
const TAIL_BYTES: usize = 8 * (PTR_BYTES < 8) as usize - PTR_BYTES * (PTR_BYTES < 8) as usize;
const N: usize = 2 + 3;

struct Sizes {
    tail: [u8; TAIL_BYTES],
    span: [u8; PTR_BYTES],
    wide: [u16; N * 2],
    limits: [u8; crate::limits::MAX],
}

fn main() {
    let sizes = Sizes {
        tail: [0; TAIL_BYTES],
        span: [1; PTR_BYTES],
        wide: [2; N * 2],
        limits: [3; crate::limits::MAX],
    };
    println!("{}", sizes.tail.len());
    println!("{}", sizes.span.len());
    println!("{}", sizes.wide.len());
    println!("{}", sizes.limits.len());
}
