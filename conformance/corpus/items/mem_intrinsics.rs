// kind = "pass"
// stdout = "1 8 1 4\n8 8\n24 16\n24 24\n16 2\n8 1\n8\n9 7\n10 20 1 2\n3 42\n4 5 0 0\n55 0\n9 8 7 6\ndrop 3\nforgotten\n"
// exit = 0
// ---
// `core::mem`: a size a program asks for and the size the backend allocates are one
// answer, `swap`/`replace`/`take` move a value's bytes, `drop` runs the destructor a
// scope's end would, and `MaybeUninit` is a slot the program owns before it holds
// anything. Every line's value is compared with rustc's, which is what makes this a
// divergence check and not a smoke test: the enum, the array and the aligned scalar
// are here because a size that is wrong on any of them shows up as a number.
use core::mem;
use core::mem::MaybeUninit;

struct Pair {
    small: u8,
    large: u64,
}

enum Shape {
    Dot,
    Line(u64),
}

struct Loud {
    n: u64,
}

impl Drop for Loud {
    fn drop(&mut self) {
        println!("drop {}", self.n);
    }
}

fn main() {
    println!("{} {} {} {}", mem::size_of::<u8>(), mem::size_of::<u64>(), mem::size_of::<bool>(), mem::size_of::<char>());
    println!("{} {}", mem::size_of::<f64>(), mem::size_of::<usize>());
    println!("{} {}", mem::size_of::<[u8; 24]>(), mem::size_of::<Pair>());
    println!("{} {}", mem::size_of::<Vec<u8>>(), mem::size_of::<String>());
    println!("{} {}", mem::size_of::<Shape>(), mem::size_of::<Option<u8>>());
    println!("{} {}", mem::align_of::<u64>(), mem::align_of::<[u8; 24]>());

    let big = 7u64;
    println!("{}", mem::size_of_val(&big));

    let mut left: u64 = 7;
    let mut right: u64 = 9;
    mem::swap(&mut left, &mut right);
    println!("{} {}", left, right);

    let mut first = Pair { small: 1, large: 2 };
    let mut second = Pair { small: 10, large: 20 };
    mem::swap(&mut first, &mut second);
    println!("{} {} {} {}", first.small, first.large, second.small, second.large);

    let mut slot: u32 = 3;
    let was = mem::replace(&mut slot, 42);
    println!("{} {}", was, slot);

    let mut old = Pair { small: 4, large: 5 };
    let taken = mem::replace(&mut old, Pair { small: 0, large: 0 });
    println!("{} {} {} {}", taken.small, taken.large, old.small, old.large);

    let mut counter: i64 = 55;
    let emptied = mem::take(&mut counter);
    println!("{} {}", emptied, counter);

    let mut buffer: MaybeUninit<[u8; 4]> = MaybeUninit::uninit();
    buffer.write([9, 8, 7, 6]);
    let written = unsafe { buffer.assume_init() };
    println!("{} {} {} {}", written[0], written[1], written[2], written[3]);

    let dropped = Box::new(11u64);
    mem::forget(dropped);
    mem::drop(Loud { n: 3 });
    println!("forgotten");
}
