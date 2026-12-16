// The shapes a `Copy` promise is asked of that have a size, and the one the
// refusal cases beside this one are about: `[u8]`, `str` and `dyn Trait` have
// none, so no `impl` can copy them — but `[T; N]`, a tuple of copyables, a
// shared reference and a derive all do, and an `impl` of a marker-supertrait
// trait for one of those is rustc's accepted program.
//
// Each subject is used the way `Copy` is meant to be used — handed to something
// that takes it by value and read again afterwards — so a build that registers
// the impl but copies nothing shows a moved value rather than a passing file.
struct Pair {
    left: u8,
    right: u8,
}

#[derive(Clone, Copy)]
struct Point {
    x: u8,
    y: u8,
}

impl Clone for Pair {
    fn clone(&self) -> Pair {
        Pair { left: self.left, right: self.right }
    }
}

impl Copy for Pair {}

trait Num: Copy {}

impl Num for [u8; 4] {}

impl Num for (u8, i64) {}

impl Num for &'static str {}

impl Num for Point {}

impl Num for Pair {}

fn twice<T: Num>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let (a, b) = twice([1u8, 2, 3, 4]);
    println!("{} {} {}", a[0], b[3], b[0]);
    let (c, d) = twice((7u8, -9i64));
    println!("{} {} {} {}", c.0, d.0, c.1, d.1);
    let (e, f) = twice("ab");
    println!("{} {} {}", e, f, e.len());
    let (g, h) = twice(Point { x: 5, y: 6 });
    println!("{} {} {}", g.x, h.y, g.y);
    let (i, j) = twice(Pair { left: 8, right: 9 });
    println!("{} {} {}", i.left, j.right, j.left);
}
