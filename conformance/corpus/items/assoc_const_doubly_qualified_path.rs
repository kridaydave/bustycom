// kind = "pass"
// stdout = "3\n24\n9\n"
// exit = 0
// ---
// An associated constant read through a doubly-qualified path:
// `<<V as Vector>::Eq as CmpEq>::Mask::FIRST_OFFSET` is the shape memchr writes
// at `src/arch/generic/memchr.rs:154`, where the item is a function. The path
// walks one associated type and then reads on the type it settled to: `Eq`
// through the trait the qualifier names, `Mask` through the qualifier's own
// trait, and the constant on `Mask`, which for `Narrow` is a primitive — so the
// tail is read where `<u8>::BITS` is read from. A second *type* in the tail
// (`<S as A>::B::D::N`) is rustc's `E0223`, not a longer walk: the trait that
// declares `D` is written as that hop's own qualifier, which is what the nested
// spelling above does.
trait MoveMask: Copy {
    const FIRST_OFFSET: usize;
}

trait CmpEq: Copy {
    type Mask: MoveMask;
}

trait Vector {
    type Eq: CmpEq;
}

#[derive(Clone, Copy)]
struct Wide;
#[derive(Clone, Copy)]
struct WideEq;
#[derive(Clone, Copy)]
struct WideMask(u32);

impl Vector for Wide {
    type Eq = WideEq;
}

impl CmpEq for WideEq {
    type Mask = WideMask;
}

impl MoveMask for WideMask {
    const FIRST_OFFSET: usize = 3;
}

#[derive(Clone, Copy)]
struct Narrow;
#[derive(Clone, Copy)]
struct NarrowEq;

impl Vector for Narrow {
    type Eq = NarrowEq;
}

impl CmpEq for NarrowEq {
    type Mask = u8;
}

impl MoveMask for u8 {
    const FIRST_OFFSET: usize = 9;
}

fn offset<V: Vector>() -> usize {
    <<V as Vector>::Eq as CmpEq>::Mask::FIRST_OFFSET
}

fn main() {
    let direct = <<Wide as Vector>::Eq as CmpEq>::Mask::FIRST_OFFSET;
    println!("{}", direct);
    println!("{}", offset::<Wide>() * 8);
    println!("{}", offset::<Narrow>());
}
