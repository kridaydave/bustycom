// kind = "pass"
// stdout = "4 300\n8 9\n2 5\n0 8 77\n"
// exit = 0
//
// A zero-sized field occupies no byte and does not move the field after it: rustc lays
// `S { a: Reset, b: u8, c: u16 }` out as 4 bytes with `c` at offset 2, `Mid { a: u8, m:
// Reset, b: u32 }` as 8 with `b` at 4, `Tail { a: u16, t: Reset }` as 2, and a struct
// whose only field is zero-sized as 0. Each line prints a size and the value of a field
// the zero-sized member sits in front of, so a member that shifted an offset shows up as
// a wrong number rather than as a compile error.
// ---
#[derive(Copy, Clone)]
struct Reset;

struct S {
    a: Reset,
    b: u8,
    c: u16,
}

struct Mid {
    a: u8,
    m: Reset,
    b: u32,
}

struct Tail {
    a: u16,
    t: Reset,
}

struct Only {
    r: Reset,
}

struct Outer {
    head: u8,
    inner: Only,
    tail: u32,
}

fn main() {
    println!("{} {}", core::mem::size_of::<S>(), S { a: Reset, b: 7, c: 300 }.c);
    println!("{} {}", core::mem::size_of::<Mid>(), Mid { a: 1, m: Reset, b: 9 }.b);
    println!("{} {}", core::mem::size_of::<Tail>(), Tail { a: 5, t: Reset }.a);
    println!(
        "{} {} {}",
        core::mem::size_of::<Only>(),
        core::mem::size_of::<Outer>(),
        Outer { head: 3, inner: Only { r: Reset }, tail: 77 }.tail
    );
}
