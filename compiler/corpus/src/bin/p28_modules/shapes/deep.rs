use crate::shapes::Point;

pub fn scaled(p: &Point, factor: i32) -> i32 {
    (p.x + p.y) * factor
}

fn unused_private() -> i32 {
    0
}
