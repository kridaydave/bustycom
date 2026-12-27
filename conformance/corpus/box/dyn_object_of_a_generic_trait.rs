// kind = "pass"
// stdout = "show 105\nlabel 42\nsum 3\n"
// exit = 0
//
// A trait object of a generic trait: `Box<dyn Show<i64>>` and, as syn's
// `punctuated.rs` writes it, `dyn IterTrait<'a, T>`. The object type carries the
// arguments it was written with, and a call through the object reads the trait's
// declaration at them — the method's `T` is the argument the object named, and a
// supertrait's binding (`Counted<T>: Iterator<Item = T>`) is substituted the
// same way, so `next` answers `Option<i64>` and not `Option<Self::Item>`.
//
// The concrete type implements `Show<i64>` and `Counted<i64>` only: the coercion
// is at that instantiation, so the impl answering the vtable is the one written
// at the object's arguments.
// ---
trait Show<T> {
    fn show(&self) -> T;
}

trait Counted<T>: Iterator<Item = T> {
    fn label(&self) -> i64;
}

struct Two {
    n: i64,
}

impl Iterator for Two {
    type Item = i64;
    fn next(&mut self) -> Option<i64> {
        if self.n < 2 {
            self.n += 1;
            Some(self.n)
        } else {
            None
        }
    }
}

impl Show<i64> for Two {
    fn show(&self) -> i64 {
        self.n + 100
    }
}

impl Counted<i64> for Two {
    fn label(&self) -> i64 {
        42
    }
}

fn main() {
    let d: Box<dyn Show<i64>> = Box::new(Two { n: 5 });
    println!("show {}", d.show());

    let mut c: Box<dyn Counted<i64>> = Box::new(Two { n: 0 });
    println!("label {}", c.label());
    let mut sum = 0i64;
    while let Some(x) = c.next() {
        sum += x;
    }
    println!("sum {}", sum);
}
