// A number as a receiver: `impl<K: Kernel> Carrier<K> for u64` with
// `fn carry(&self, key: &K)`, and a `u64` impl of three other receiver kinds —
// `&mut self`, `&self` and `self` — beside the same trait implemented for a
// struct, so one generic body (`twice`, `read`) is checked at both.
//
// The borrow of a number is the address of the value, the shape `&0` already has
// (`Ty::PrimRef`), which is what lets a `&self` method write nothing and a
// `&mut self` method write through `*self`.
//
// The last block is the integer surface a real crate reaches for: `rotate_left`
// and `rotate_right` at three widths, including a rotation by zero.
trait Kernel {
    fn seed(&self) -> u64;
}

trait Carrier<K: Kernel> {
    fn carry(&self, key: &K) -> u64;
}

impl<K: Kernel> Carrier<K> for u64 {
    fn carry(&self, key: &K) -> u64 {
        key.seed() ^ *self
    }
}

struct Mark {
    index: u64,
}

impl Kernel for Mark {
    fn seed(&self) -> u64 {
        self.index + 1
    }
}

trait Step {
    fn bump(&mut self) -> u64;
    fn peek(&self) -> u64;
    fn taken(self) -> u64;
}

impl Step for u64 {
    fn bump(&mut self) -> u64 {
        *self = *self + 1;
        *self
    }
    fn peek(&self) -> u64 {
        *self * 2
    }
    fn taken(self) -> u64 {
        self + 100
    }
}

impl Step for Mark {
    fn bump(&mut self) -> u64 {
        self.index = self.index + 2;
        self.index
    }
    fn peek(&self) -> u64 {
        self.index * 3
    }
    fn taken(self) -> u64 {
        self.index + 200
    }
}

fn twice<S: Step>(s: &mut S) -> u64 {
    s.bump();
    s.bump()
}

fn read<S: Step>(s: &S) -> u64 {
    s.peek()
}

fn main() {
    let mut v = 7u64;
    println!("{} {} {}", v.bump(), v.peek(), twice(&mut v));
    println!("{}", v.taken());
    println!("{}", read(&v));

    let mut mark = Mark { index: 1 };
    println!("{} {} {}", mark.bump(), twice(&mut mark), read(&mark));

    let a = 0x8000_0000_0000_0001u64;
    println!("{} {} {}", a.rotate_left(4), a.rotate_right(4), a.rotate_left(0));
    let c = 0xDEAD_BEEFu32;
    println!("{} {} {}", c.rotate_left(7), c.rotate_right(7), 5u8.rotate_left(3));

    let m = Mark { index: 5 };
    println!("{}", 7u64.carry(&m));
}
