// The names the prelude provides: `Option` with its constructors and its tag
// readers, `unwrap_or` on both branches, `From` on a user type, and `&str` as a
// nameable type whose length is read.

struct Metres(u32);

impl From<u32> for Metres {
    fn from(value: u32) -> Metres {
        Metres(value)
    }
}

fn pick(x: u32) -> Option<u32> {
    if x > 2 {
        Some(x)
    } else {
        None
    }
}

fn main() {
    let metres = Metres::from(7);
    println!("{}", metres.0);

    let some = pick(5);
    println!("{}", some.unwrap_or(0));
    println!("{}", some.is_some());

    let none = pick(1);
    println!("{}", none.unwrap_or(9));
    println!("{}", none.is_none());

    let text: &str = "hello";
    println!("{}", text.len());
    let empty: &str = "";
    println!("{}", empty.len());
}
