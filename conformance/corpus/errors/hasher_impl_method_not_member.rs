// kind = "error"
// code = "E0407"
//
// The same refusal on a std trait rather than one this crate declares, and every
// other member is written correctly so the only member left is the name rustc's
// `Hasher` does not have: `method `write_bool` is not a member of trait
// `Hasher``. `write_bool` is `Fnv`'s own method in the spliced `core::hash` and
// not a `Hasher` member, which is the shape that used to be accepted here.
// ---
use std::hash::Hasher;

struct Fold {
    total: u64,
}

impl Hasher for Fold {
    fn write(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        while i < bytes.len() {
            self.total = self.total * 31 + bytes[i] as u64;
            i = i + 1;
        }
    }

    fn finish(&self) -> u64 {
        self.total
    }

    fn write_u8(&mut self, value: u8) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u16(&mut self, value: u16) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u32(&mut self, value: u32) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u64(&mut self, value: u64) {
        self.total = self.total * 31 + value;
    }

    fn write_usize(&mut self, value: usize) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i8(&mut self, value: i8) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i16(&mut self, value: i16) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i32(&mut self, value: i32) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i64(&mut self, value: i64) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_isize(&mut self, value: isize) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_bool(&mut self, value: bool) {
        let _ = value;
    }
}

fn main() {
    let mut fold = Fold { total: 0 };
    fold.write_u8(7);
    println!("{}", fold.finish());
}
