// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// a generic type whose argument list holds only lifetimes erases to the bare
// type, including in a body's turbofish
// ---
struct Cursor<'a> {
    x: &'a u8,
}

fn f<'c, 'a>(to: Cursor<'c>) -> Cursor<'a> {
    unsafe { core::mem::transmute::<Cursor<'c>, Cursor<'a>>(to) }
}

fn main() {
    let n = 3u8;
    let c = Cursor { x: &n };
    let d = f(c);
    println!("{}", *d.x);
}
