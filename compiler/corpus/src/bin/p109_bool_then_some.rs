// `bool::then_some` — clap_builder's `ValueRange::num_values`, which is
// `self.is_fixed().then_some(self.start_inclusive)` (`src/builder/range.rs:116`).
// rustc's `impl bool { pub fn then_some<T>(self, t: T) -> Option<T> }` answers
// `Some(t)` where the condition holds and `None` otherwise, and `t` is an *argument*:
// a value taken at the call whether or not the condition holds, which is the whole
// difference from `then`'s closure. Before this landed the call was
// `E0599 no method named then_some found for bool`.
//
// The shapes are the ones a caller writes: both conditions, the argument's own type
// as the payload, a written `Option<T>` answer that types the argument, an owning
// payload released on both paths, and clap's own line over a `usize`.

struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn side(n: u32) -> u32 {
    println!("side({n})");
    n
}

fn num_values(start: usize, end: usize) -> Option<usize> {
    (start == end).then_some(start)
}

fn main() {
    println!("{:?}", true.then_some(1u8));
    println!("{:?}", false.then_some(1u8));
    println!("{:?}", false.then_some(side(2)));
    println!("{:?}", true.then_some(side(3)));
    let written: Option<u8> = true.then_some(9);
    println!("{:?}", written);
    println!("{:?}", num_values(4, 4));
    println!("{:?}", num_values(4, 5));

    let gone = false.then_some(Noisy("gone"));
    println!("{}", gone.is_none());
    let kept = true.then_some(Noisy("kept"));
    println!("{}", kept.unwrap().0);

    let text = false.then_some(String::from("nope"));
    println!("{} {}", text.is_none(), true.then_some(String::from("yes")).unwrap());

    let x = 7u8;
    let borrow: Option<&u8> = true.then_some(&x);
    println!("{:?}", borrow);
    println!("{:?}", true.then_some("hi"));
    println!("{}", false.then_some(5).unwrap_or(0));
    println!("{}", true.then_some(Some(2)).unwrap().unwrap());
}
