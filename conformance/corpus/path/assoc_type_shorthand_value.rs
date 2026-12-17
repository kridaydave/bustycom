// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `V::Mask::first_offset` read as a *value*: the qualifier is a parameter and a run
// of associated types, so it names a type and not an item in a module called `V`.
// memchr's vector searchers hand a mask's method to a `impl Fn(V::Mask) -> usize`
// parameter this way, and the shorthand is what rustc accepts there.
// ---
trait MoveMask: Copy {
    fn first_offset(self) -> usize;
}

trait Vector: Copy {
    type Mask: MoveMask;
    fn movemask(self) -> Self::Mask;
}

#[derive(Clone, Copy)]
struct Mask(u32);

#[derive(Clone, Copy)]
struct Vec16(u8);

impl MoveMask for Mask {
    fn first_offset(self) -> usize {
        self.0 as usize
    }
}

impl Vector for Vec16 {
    type Mask = Mask;
    fn movemask(self) -> Mask {
        Mask(self.0 as u32)
    }
}

struct One<V> {
    v1: V,
}

impl<V: Vector> One<V> {
    fn find(&self) -> usize {
        let topos = V::Mask::first_offset;
        self.chunk(self.v1, topos)
    }

    fn chunk(&self, v: V, mask_to_offset: impl Fn(V::Mask) -> usize) -> usize {
        mask_to_offset(v.movemask())
    }
}

fn main() {
    let one = One { v1: Vec16(7) };
    println!("{}", one.find());
}
