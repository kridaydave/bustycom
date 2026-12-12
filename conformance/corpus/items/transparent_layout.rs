// kind = "pass"
// stdout = "4 4\n0 1\n8 4\n8 8\n"
// exit = 0
//
// `#[repr(transparent)]` is a promise that a struct *is* its one field: same size,
// same alignment, same layout in a container, same ABI by value. This pins the
// promise against rustc's answers, including the two shapes a "one field" reading
// of the rule would get wrong — a trailing `()` (a 1-ZST, which changes nothing)
// and a fieldless transparent struct, which is a zero-sized type rather than an
// error.
// ---
#[repr(transparent)]
struct Wrapped(u32, ());

#[repr(transparent)]
struct Empty;

#[repr(transparent)]
struct Wide(u64);

struct Holder {
    a: u8,
    w: Wrapped,
}

fn main() {
    println!("{} {}", core::mem::size_of::<Wrapped>(), core::mem::align_of::<Wrapped>());
    println!("{} {}", core::mem::size_of::<Empty>(), core::mem::align_of::<Empty>());
    println!("{} {}", core::mem::size_of::<Holder>(), core::mem::align_of::<Holder>());
    println!("{} {}", core::mem::size_of::<Wide>(), core::mem::align_of::<Wide>());
}
