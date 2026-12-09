// kind = "pass"
// stdout = "4 7\n4 6\n"
// exit = 0
//
// `Self::Buffer` inside a `macro_rules!` transcriber: a `fn` the macro writes has
// its parameter name freshened, and `Self::` is a type the impl already has, not a
// name the transcriber bound. The same path is written as a parameter type and as
// a return type, and the impl answers both.
// ---
trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> usize;
    fn empty(self) -> Self::Buffer;
}

macro_rules! impl_size {
    ($t:ty, $v:expr) => {
        impl Sealed for $t {
            type Buffer = [u8; 4];
            fn write(self, buf: &mut Self::Buffer) -> usize {
                buf[0] = self as u8;
                buf.len()
            }
            fn empty(self) -> Self::Buffer {
                let mut b: Self::Buffer = [0u8; 4];
                b[1] = $v;
                b
            }
        }
    };
}

impl_size!(u16, 1);
impl_size!(u32, 6);

fn main() {
    let mut b = [0u8; 4];
    let n = 7u16.write(&mut b);
    println!("{} {}", n, b[0]);
    let e = 9u32.empty();
    println!("{} {}", e.len(), e[1]);
}
