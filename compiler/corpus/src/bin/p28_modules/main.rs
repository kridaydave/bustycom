// Modules, files and imports: `mod shapes;` names a file beside this one, its
// `mod point;` a file inside `shapes/`, `pub use` re-exports a function through
// another file, and every path below `main` crosses a module boundary.

mod facade;
mod shapes;

use crate::facade::label;

fn main() {
    let p = shapes::point::Point::new(3, 4);
    println!("{}", shapes::area(&p));
    println!("{}", label(&p));
    println!("{}", shapes::deep::scaled(&p, 2));
}
