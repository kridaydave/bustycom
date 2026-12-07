use crate::shapes::point::Point;

pub fn label(p: &Point) -> i32 {
    p.x * 10 + p.y
}
