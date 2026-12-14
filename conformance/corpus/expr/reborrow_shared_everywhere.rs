// kind = "pass"
// stdout = "4 7 7 30 4 3 3\n"
// exit = 0
//
// A `&mut T` standing where a `&T` is wanted, in every position and every
// spelling of the reference: a call argument (`take(m)`), a direct borrow into an
// annotated binding, a return (`widen`), a tuple-struct constructor
// (`Seen(&mut d)`), a `Box::leak` that hands back `&mut u32` where `&u32` is
// asked for, a container behind the reference (`&mut String`, `&mut Vec<u8>`)
// and an open parameter (`identity(&mut e)`, which binds `T` to `u32`). Each is
// rustc's reborrow: one word, a weaker promise, no copy — and every value read
// here is distinct, so a wrong pointee prints a wrong number rather than
// compiling.
// ---
struct Seen<'a>(&'a u32);

fn take(x: &u32) -> u32 {
    *x
}

fn identity<T>(x: &T) -> &T {
    x
}

fn widen<'a>(x: &'a mut u32) -> &'a u32 {
    x
}

fn text(s: &String) -> usize {
    s.len()
}

fn bytes(v: &Vec<u8>) -> u8 {
    v[0]
}

fn main() {
    let mut a = 3u32;
    let mut b = 3u32;
    let mut c = 3u32;
    let mut d = 3u32;
    let mut e = 3u32;
    let m = &mut a;
    let keep = take(m) + 1;
    let s1: &u32 = &mut b;
    let s2 = widen(&mut c);
    let s3 = Seen(&mut d);
    let s4 = identity(&mut e);
    let leaked: &u32 = Box::leak(Box::new(7u32));
    let mut t = String::from("hi");
    let mut v = vec![9u8, 8];
    let tail = text(&mut t)
        + (bytes(&mut v) as usize)
        + (*s1 as usize)
        + (*s2 as usize)
        + (*s3.0 as usize)
        + (*s4 as usize)
        + (*leaked as usize);
    println!("{} {} {} {} {} {} {}", keep, keep + 3, keep + 3, tail, *m + 1, *s1, *s2);
}
