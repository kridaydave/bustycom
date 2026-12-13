//! Monomorphisation: three instantiations of one generic, plus a trait bound
//! and two of another.
//!
//! The generic takes scalars rather than `&[T]`, and the trait methods are
//! taken by `&T`: this build refuses a slice whose element is a type parameter
//! (`&[{type parameter}]`), an `Option<{type parameter}>`, and a borrow of a
//! temporary. Each is a wall for the conformance corpus, not a codegen case.

pub trait Rated {
    fn rating(&self) -> u32;
}

impl Rated for u8 {
    fn rating(&self) -> u32 {
        u32::from(*self)
    }
}

impl Rated for &str {
    fn rating(&self) -> u32 {
        self.len() as u32
    }
}

pub fn largest3<T: PartialOrd + Copy>(a: T, b: T, c: T) -> T {
    let mut best = a;
    if b > best {
        best = b;
    }
    if c > best {
        best = c;
    }
    best
}

pub fn rating_of<T: Rated>(item: &T) -> u32 {
    item.rating()
}

pub fn use_all() -> u32 {
    let small = largest3(3u8, 9, 2);
    let wide = largest3(0i32, 2, 3) as u32;
    let real = largest3(1.5f64, 2.5, 0.5) as u32;
    rating_of(&small) + rating_of(&4u8) + rating_of(&"ab") + wide + real
}
