//! A method that declares its own type parameters.
//!
//! `impl Buffer { fn format<I: Integer>(&mut self, i: I) -> usize }` is itoa's
//! shape: the parameter is settled from the argument at each call, its bound is
//! asked of that argument, and the body is checked once per instantiation — so
//! two calls at two types print two different answers. A turbofish names the
//! parameter instead of letting the argument settle it, and a method on a generic
//! impl carries both its own parameter and its impl's.

trait Integer: Copy {
    const MAX_STR_LEN: usize;

    fn rank(self) -> usize;
}

impl Integer for u8 {
    const MAX_STR_LEN: usize = 3;

    fn rank(self) -> usize {
        self as usize
    }
}

impl Integer for u64 {
    const MAX_STR_LEN: usize = 20;

    fn rank(self) -> usize {
        self as usize
    }
}

struct Buffer {
    touched: u8,
}

impl Buffer {
    fn format<I: Integer>(&mut self, i: I) -> usize {
        self.touched = 1;
        I::MAX_STR_LEN + i.rank()
    }
}

struct Holder<T> {
    value: T,
}

impl<T> Holder<T> {
    fn ask<U: Integer>(&mut self, other: U) -> usize {
        U::MAX_STR_LEN * 2 + other.rank()
    }
}

fn main() {
    let mut buffer = Buffer { touched: 0 };
    println!("{} {}", buffer.format(7u8), buffer.format(9u64));
    println!("{}", buffer.touched);
    println!("{} {}", buffer.format::<u8>(2u8), buffer.format::<u64>(4u64));
    let mut holder = Holder { value: 1u8 };
    println!("{} {}", holder.ask(1u8), holder.ask(3u64));
    println!("{}", holder.value);
}
