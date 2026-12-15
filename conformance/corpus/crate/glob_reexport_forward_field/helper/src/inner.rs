pub struct Envelope {
    pub point: Point,
}

pub struct Point {
    pub x: u32,
    pub y: u32,
}

pub enum Shape {
    Dot(Point),
    Empty,
}

pub trait Named {
    fn name(&self) -> u32;
}

impl Named for Envelope {
    fn name(&self) -> u32 {
        self.point.x + self.point.y
    }
}
