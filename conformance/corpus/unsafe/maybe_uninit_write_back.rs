// kind = "pass"
// stdout = "7 0\n4 2030\n"
// exit = 0
// ---
// itoa's `Unsigned::fmt` writes decimal digits backwards into an uninitialised
// byte buffer and answers the offset it stopped at: `self.bytes
// .get_unchecked_mut(offset).write(b'0' + last)` past a length taken at entry,
// with the digit masked (`(v % 10) as u8 & 15`) so the byte written is a digit
// whatever the width. Reading the tail back with `assume_init` is what says the
// bytes the offset names are the ones written.
use core::mem::MaybeUninit;

struct Buffer {
    bytes: [MaybeUninit<u8>; 8],
}

impl Buffer {
    fn new() -> Buffer {
        Buffer { bytes: [MaybeUninit::<u8>::uninit(); 8] }
    }

    fn format(&mut self, mut v: u32) -> usize {
        let mut offset = self.bytes.len();
        if v == 0 {
            offset -= 1;
            unsafe { self.bytes.get_unchecked_mut(offset).write(b'0') };
        }
        while v != 0 {
            offset -= 1;
            let last = (v % 10) as u8 & 15;
            unsafe { self.bytes.get_unchecked_mut(offset).write(b'0' + last) };
            v /= 10;
        }
        offset
    }

    fn read_from(&self, offset: usize) -> u32 {
        let mut back = 0u32;
        let mut i = offset;
        while i < self.bytes.len() {
            back = back * 10 + unsafe { self.bytes[i].assume_init() } as u32 - b'0' as u32;
            i += 1;
        }
        back
    }
}

fn main() {
    let mut b = Buffer::new();
    let off = b.format(0);
    println!("{} {}", off, b.read_from(off));
    let off = b.format(2030);
    println!("{} {}", off, b.read_from(off));
}
