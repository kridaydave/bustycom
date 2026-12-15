// kind = "pass"
// stdout = "4\ntrue\n2\n7\n4 K\ntrue ?\n8\n3\n"
// exit = 0
// ---
// A `char` leaves every encoding at or above `0x11_0000` unused, so rustc's
// `Option<char>` is four bytes and its `None` is that pattern — not zero, which
// is a `char` (`'\0'`). A function pointer and a shared reference leave the null
// address, so `Option<fn()>` is one word. `Option<u8>` is two: every byte is a
// value, so the tag has nowhere to go.
//
// The last four lines are the values rather than the widths: an `as_ref` over a
// niche'd option, its `None`, and a call through a function pointer held in one.
use std::mem::size_of;

fn nth(v: &[u32]) -> Option<&u32> {
    let got = v.get(3)?;
    Some(got)
}

fn main() {
    let four = [1u32, 2, 3, 4];
    let three = [1u32, 2, 3];
    println!("{}", match nth(&four) { Some(v) => *v, None => 0 });
    println!("{}", nth(&three).is_none());
    println!("{}", match four.get(1) { Some(v) => *v, None => 0 });
    let mut x = 5u32;
    let m: Option<&mut u32> = Some(&mut x);
    if let Some(r) = m { *r += 2; }
    println!("{}", x);
    let c: Option<char> = Some('K');
    println!("{} {}", size_of::<Option<char>>(), c.as_ref().map(|v| *v).unwrap_or('?'));
    let n: Option<char> = None;
    println!("{} {}", n.is_none(), n.unwrap_or('?'));
    println!("{}", size_of::<Option<fn()>>());
    let f: Option<fn() -> u8> = Some(|| 3u8);
    println!("{}", f.map(|g| g()).unwrap_or(0));
}
