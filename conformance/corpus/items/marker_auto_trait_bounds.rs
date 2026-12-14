// kind = "pass"
// stdout = "3 4 5\n16 six\n"
// exit = 0
//
// `Send` and `Sync` are auto traits. rustc implements both for every type whose
// fields are likewise, so a bound on either is an obligation a value keeps rather
// than a promise a crate writes, and `fn take<T: Send>(v: T)` given a `u32` is
// ordinary code — `clap_builder` writes `dyn Any + Send + Sync`, `memchr` writes
// `assert_send_sync::<T>`, `syn` writes `unsafe impl<T: Copy> Send for
// ThreadBound<T>`. The last line is the marker field: a `PhantomData<&'a u8>`
// beside a `&'a str` leaves the struct 16 bytes, which is what tells a layout that
// gave the marker a slot from one that did not.
// ---
use core::marker::PhantomData;

struct Tagged<'a> {
    text: &'a str,
    marker: PhantomData<&'a u8>,
}

fn sendable<T: Send>(value: T) -> T {
    value
}

fn shared<T: Sync>(value: T) -> T {
    value
}

fn both<T: Send + Sync + Copy>(value: T) -> T {
    value
}

fn main() {
    println!("{} {} {}", sendable(3u32), shared(4u16), both(5u8));
    let tagged = Tagged { text: "six", marker: PhantomData };
    println!("{} {}", core::mem::size_of::<Tagged>(), sendable(shared(tagged)).text);
}
