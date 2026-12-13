// kind = "pass"
// stdout = "4 8\n"
// exit = 0
//
// A trait may type an associated constant as a projection: `const WIDTH: Self::T`
// is whatever the impl binds `T` to, so the impl's written type is compared
// against that binding rather than against the projection. The block's bindings
// are declared after its constants, which is why the comparison reads the block's
// own binding of `W` rather than a table that does not have it yet.
// ---
trait Spec {
    type W;
    const WIDTH: Self::W;
}

struct Narrow;

impl Spec for Narrow {
    type W = u32;
    const WIDTH: u32 = 4;
}

struct Wide;

impl Spec for Wide {
    type W = u64;
    const WIDTH: u64 = 8;
}

fn main() {
    println!("{} {}", Narrow::WIDTH, Wide::WIDTH);
}
