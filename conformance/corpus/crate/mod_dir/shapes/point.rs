pub struct Point {
    pub x: i32,
}

impl Point {
    pub fn new(x: i32) -> Point {
        Point { x: x }
    }
}

pub fn twice(p: &Point) -> i32 {
    p.x * 2
}
