//! Monomorphisation: three instantiations of one generic, plus a trait bound.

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

pub fn largest<T: PartialOrd + Copy>(items: &[T]) -> Option<T> {
    let mut best = *items.first()?;
    for &item in &items[1..] {
        if item > best {
            best = item;
        }
    }
    Some(best)
}

pub fn total_rating<T: Rated>(items: &[T]) -> u32 {
    items.iter().map(Rated::rating).sum()
}

pub fn use_all() -> u32 {
    let a = largest(&[3u8, 9, 2]).unwrap_or(0);
    let b = largest(&[1.5f64, 2.5]).map(|v| v as u32).unwrap_or(0);
    total_rating(&[a as u8, 4]) + total_rating(&["ab", "cde"]) + b
}
