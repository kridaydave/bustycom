// kind = "pass"
// stdout = "9 10\n0 3\n10 3\n"
// exit = 0
// ---
// itoa's per-width buffer: `trait Sealed: Copy { type Buffer: 'static; fn
// write(self, buf: &mut Self::Buffer) -> usize; }` with `type Buffer = [u8;
// Self::MAX_STR_LEN]` in each impl, where `MAX_STR_LEN` is a constant of the
// *supertrait* `Integer`. An associated type whose own size is an associated
// constant of a bound is what lets one generic `format` answer every width; the
// buffers are `u8` arrays here so the sizes read as numbers.
trait Integer: Sealed {
    const MAX_STR_LEN: usize;
}

trait Sealed: Copy {
    type Buffer: 'static;
    fn write(self, buf: &mut Self::Buffer) -> usize;
}

impl Integer for u32 {
    const MAX_STR_LEN: usize = 10;
}

impl Sealed for u32 {
    type Buffer = [u8; Self::MAX_STR_LEN];

    fn write(self, buf: &mut Self::Buffer) -> usize {
        write_into(self, buf)
    }
}

impl Integer for u8 {
    const MAX_STR_LEN: usize = 3;
}

impl Sealed for u8 {
    type Buffer = [u8; Self::MAX_STR_LEN];

    fn write(self, buf: &mut Self::Buffer) -> usize {
        write_into(self as u32, buf)
    }
}

fn write_into(mut v: u32, buf: &mut [u8]) -> usize {
    let mut offset = buf.len();
    if v == 0 {
        offset -= 1;
        buf[offset] = b'0';
    }
    while v != 0 {
        offset -= 1;
        buf[offset] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    offset
}

fn main() {
    let mut wide: <u32 as Sealed>::Buffer = [0; 10];
    let n = 7u32.write(&mut wide);
    println!("{} {}", n, wide.len());
    let mut narrow: <u8 as Sealed>::Buffer = [0; 3];
    let n = 200u8.write(&mut narrow);
    println!("{} {}", n, narrow.len());
    println!("{} {}", u32::MAX_STR_LEN, u8::MAX_STR_LEN);
}
