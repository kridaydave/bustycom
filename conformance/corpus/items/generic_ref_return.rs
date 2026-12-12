// kind = "pass"
// stdout = "4\n9\n9\n5\n7\n1 20\n1\n"
// exit = 0
//
// A function returning a reference to a **type parameter**, in both mutabilities:
// `fn id<T>(x: &T) -> &T`, `fn id_mut<T>(x: &mut T) -> &mut T`, and
// `fn right_of<T>(p: &mut Pair<T>) -> &mut T`, whose borrow is a place inside what
// the parameter points at rather than the parameter's own pointee. This build
// checks no lifetimes, so registration accepts the shape only when a reference
// parameter supplies the borrow, and the body is then held to borrowing from that
// parameter. The writes at the end go through the references the callees handed
// back, so a wrong layout would show as a wrong number.
// ---
struct Wrap<T> {
    v: T,
}

impl<T> Wrap<T> {
    fn get(&self) -> &T {
        &self.v
    }

    fn get_mut(&mut self) -> &mut T {
        &mut self.v
    }

    fn through_binding(&self) -> &T {
        let r = &self.v;
        r
    }
}

struct Pair<T> {
    left: T,
    right: T,
}

fn id<T>(x: &T) -> &T {
    x
}

fn id_mut<T>(x: &mut T) -> &mut T {
    x
}

fn right_of<T>(p: &mut Pair<T>) -> &mut T {
    &mut p.right
}

fn first(p: &Pair<i32>) -> i32 {
    *id(&p.left)
}

fn main() {
    let mut w = Wrap { v: 4i32 };
    println!("{}", *w.get());
    *w.get_mut() = 9;
    println!("{}", *w.get_mut());
    println!("{}", *w.through_binding());
    let n = 5i64;
    println!("{}", *id(&n));
    let mut m = 6i64;
    *id_mut(&mut m) = 7;
    println!("{}", m);
    let mut p = Pair { left: 1i32, right: 2i32 };
    *right_of(&mut p) = 20;
    println!("{} {}", p.left, p.right);
    println!("{}", first(&p));
}
