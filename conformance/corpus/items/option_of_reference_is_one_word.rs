// kind = "pass"
// stdout = "8 8\n8\n16\n16\n16\n2\nsome 7\nnone none\niflet 7\nmap Some(8)\nnone is_none true\nsome is_some true\n"
// exit = 0
// ---
// `Option<&T>` is the reference: rustc puts `None` in the null data word — a
// pattern no reference has — so the option costs nothing beside the pointer it
// wraps. This build answered 16 (a tag beside the address) until the niche was
// made real in the layout *and* in `Some`/`None`/`match`/`map`/`?`.
//
// The rows that must not shrink are printed too: `Option<*const u8>` is 16
// because a raw pointer's null is a value, and `Option<u8>` is 2 because a byte
// uses every pattern. A build that shrank those would be shrinking a payload's
// declared size rather than representing a niche.
use std::mem::{align_of, size_of};

fn main() {
    println!("{} {}", size_of::<Option<&u8>>(), align_of::<Option<&u8>>());
    println!("{}", size_of::<Option<&mut u8>>());
    println!("{}", size_of::<Option<&[u8]>>());
    println!("{}", size_of::<Option<&str>>());
    println!("{}", size_of::<Option<*const u8>>());
    println!("{}", size_of::<Option<u8>>());
    let a = 7u8;
    let some: Option<&u8> = Some(&a);
    let none: Option<&u8> = None;
    match some {
        Some(v) => println!("some {}", *v),
        None => println!("some NONE"),
    }
    match none {
        Some(v) => println!("none SOME {}", *v),
        None => println!("none none"),
    }
    if let Some(v) = some {
        println!("iflet {}", *v);
    }
    println!("map {:?}", some.map(|v| *v + 1));
    println!("none is_none {}", none.is_none());
    println!("some is_some {}", some.is_some());
}
