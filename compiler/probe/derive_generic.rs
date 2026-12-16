// The derives a user puts on a generic wrapper, and the bound that goes with them.
#[derive(Debug, Clone, PartialEq)]
struct Wrap<T> {
    inner: T,
    tag: u32,
}

#[derive(Debug)]
struct Pair<T> {
    left: T,
    right: T,
}

impl<T: Copy> Pair<T> {
    fn swapped(&self) -> Pair<T> {
        Pair { left: self.right, right: self.left }
    }
}

fn main() {
    let a = Wrap { inner: 5i32, tag: 1 };
    let b = a.clone();
    println!("{:?} {}", a, a == b);
    let s = Wrap { inner: String::from("x"), tag: 2 };
    println!("{:?}", s);
    println!("{:?}", Pair { left: 1, right: 2 }.swapped());
}
