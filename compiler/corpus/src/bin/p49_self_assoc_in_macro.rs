// `Self::Assoc` inside a `macro_rules!` transcriber. A `fn` the macro writes has
// its parameter names freshened so the caller's names stay apart, and `Self::` in
// that signature is the impl's own associated type, not a name the transcriber
// bound: it reads the type in a parameter position, in a return position, and in a
// `let` annotation inside the body, and the impl answers all three.

trait Sealed {
    type Buffer;
    const CAP: usize;
    fn write(self, out: &mut Self::Buffer) -> usize;
    fn fresh(self) -> Self::Buffer;
}

macro_rules! impl_size {
    ($t:ty as $prim:ty, $max:expr) => {
        impl Sealed for $t {
            type Buffer = [u8; 4];
            const CAP: usize = $max;
            fn write(self, out: &mut Self::Buffer) -> usize {
                out[0] = self as $prim as u8;
                Self::CAP
            }
            fn fresh(self) -> Self::Buffer {
                let mut b: Self::Buffer = [0u8; 4];
                b[2] = Self::CAP as u8;
                b
            }
        }
    };
}

impl_size!(u16 as u8, 11);
impl_size!(i32 as u8, 22);

fn main() {
    let mut b = [0u8; 4];
    println!("{} {}", 7u16.write(&mut b), b[0]);
    println!("{} {}", (-3i32).write(&mut b), b[0]);
    let f = 5u16.fresh();
    println!("{} {}", f.len(), f[2]);
}
