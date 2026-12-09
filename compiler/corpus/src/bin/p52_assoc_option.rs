//! A trait method whose answer is `Option<Self::Item>`: the shape `Iterator::next`
//! has, and the one this build refused to even *declare* before parametric element
//! types. An element that is an associated-type projection is open until the impl
//! normalises it, so a concrete `Self` sees `Option<u64>` and `Option<P>`.
//!
//! The refusal half is `refusals/parametric_container_unsettled.rs`, where a
//! generic container reaches codegen with nothing having instantiated it.

trait Holder {
    type Item;
    fn maybe(&self) -> Option<Self::Item>;
}

struct Counter {
    at: u64,
    stop: u64,
}

impl Holder for Counter {
    type Item = u64;

    fn maybe(&self) -> Option<u64> {
        if self.at < self.stop {
            Some(self.at)
        } else {
            None
        }
    }
}

struct Point {
    x: u64,
}

struct Boxed {
    point: Point,
}

impl Holder for Boxed {
    type Item = Point;

    fn maybe(&self) -> Option<Point> {
        Some(Point { x: self.point.x })
    }
}

fn main() {
    let c = Counter { at: 2, stop: 3 };
    match c.maybe() {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    let done = Counter { at: 3, stop: 3 };
    match done.maybe() {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    let b = Boxed { point: Point { x: 7 } };
    match b.maybe() {
        Some(p) => println!("{}", p.x),
        None => println!("none"),
    }
}
