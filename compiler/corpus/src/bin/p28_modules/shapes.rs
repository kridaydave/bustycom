pub mod deep;
pub mod point;

pub use crate::shapes::point::Point;

pub fn area(p: &Point) -> i32 {
    p.x * p.y
}
