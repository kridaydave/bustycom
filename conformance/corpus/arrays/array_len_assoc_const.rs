// kind = "pass"
// stdout = "3\n5\n3 5\n3\n6\n"
// exit = 0
//
// An array length written as an associated constant: a repeat inside an impl, an
// annotated local, a struct field sized by two different impls, and a module
// constant whose own length is one.
// ---
trait Int {
    const M: usize;
    fn bytes() -> usize;
}

impl Int for u8 {
    const M: usize = 3;
    fn bytes() -> usize {
        let a: [u8; Self::M] = [7; Self::M];
        a.len()
    }
}

impl Int for u32 {
    const M: usize = 5;
    fn bytes() -> usize {
        let a = [9u8; Self::M];
        a.len()
    }
}

struct Buf {
    small: [u8; u8::M],
    wide: [u8; u32::M],
}

const TABLE: [u16; u8::M] = [1, 2, 3];

fn sized<I: Int>() -> usize {
    let a: [u8; 3] = [1, 2, 3];
    a.len() + I::M
}

fn main() {
    println!("{}", u8::bytes());
    println!("{}", u32::bytes());
    let buf = Buf { small: [1, 2, 3], wide: [0; 5] };
    println!("{} {}", buf.small.len(), buf.wide.len());
    let table = TABLE;
    println!("{}", table[2]);
    println!("{}", sized::<u8>());
}
