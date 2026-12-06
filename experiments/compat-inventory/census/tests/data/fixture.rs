//! One of each construct the census counts, small enough to count by hand.
//! `tests/known_counts.rs` pins the visitor to these numbers.
#![no_std]
#![feature(never_type)]

#[derive(Clone, Debug)]
pub struct Wrapper<'a, T: ?Sized + 'a, const N: usize>
where
    T: Clone,
{
    pub inner: &'a T,
    pub bytes: [u8; N],
}

#[derive(Debug)]
pub union Bits {
    pub a: u32,
    pub b: f32,
}

pub trait Visitor<'a>: Sized {
    type Output;
    type Cache<'b>
    where
        'b: 'a;
    const NAME: &'static str;

    fn visit(&mut self, item: &'a str) -> Self::Output {
        self.collect(item)
    }
    fn collect(&mut self, item: &'a str) -> Self::Output;
    async fn ping(&self);
}

pub fn run<T>(f: impl FnOnce(T) -> T, t: T) -> T {
    f(t)
}

pub fn boxed(f: &dyn Fn(u8) -> u8, x: u8) -> u8 {
    f(x)
}

pub fn higher<'a>(x: &'a u8) -> &'a u8
where
    for<'b> &'b u8: IntoIterator,
{
    x
}

pub unsafe extern "C" fn native(ptr: *const u8, len: usize) -> usize {
    len
}

extern "C" {
    pub fn ext(x: i32) -> i32;
}

pub const fn twice(x: u8) -> u8 {
    x * 2
}

pub fn async_machine() {
    let fut = async { 1 };
    let _ = fut;
}

pub fn closed(x: u8) -> u8 {
    let f = move |y: u8| y + x;
    f(x)
}

pub fn chain(x: Option<u8>) -> bool {
    if let Some(v) = x && v > 2 {
        true
    } else {
        false
    }
}

pub fn let_else(x: Option<u8>) -> u8 {
    let Some(v) = x else { return 0 };
    v
}
