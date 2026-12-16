// A `&mut` binding handed to a function twice, and the value it borrows read
// afterwards: rustc reborrows at the call, so the binding is still live for the
// second call and the borrow ends after it. The `Copy` marker is a different
// question and answers false for the same type (`refusals/
// copy_bound_exclusive_borrow_impl.rs`) — a read that ends no borrow is not a
// `Copy` impl.
//
// The shared spellings beside it are the subjects the promise does hold for: an
// `impl` of a `Copy`-supertrait trait for `&'static u8`, for `&'static str` and
// for a struct behind a shared reference all compile, and are what a narrowing of
// the mutability rule would refuse first.

trait Num: Copy {}

struct Counted {
    hits: u8,
}

impl Num for &'static u8 {}
impl Num for &'static str {}
impl Num for &'static Counted {}

fn bump(x: &mut u8) {
    *x += 1;
}

fn first(values: &mut [u8]) -> u8 {
    values[0]
}

fn main() {
    let mut v = 0u8;
    let r = &mut v;
    bump(r);
    bump(r);
    println!("{}", v);
    let mut data = [1u8, 2, 3];
    let s: &mut [u8] = &mut data;
    let a = first(s);
    let b = first(s);
    println!("{} {}", a, b);
    let counted = Counted { hits: 4 };
    let shared: &Counted = &counted;
    let text: &str = "abc";
    let byte = 9u8;
    let number: &u8 = &byte;
    println!("{} {} {}", shared.hits, text.len(), *number);
}
