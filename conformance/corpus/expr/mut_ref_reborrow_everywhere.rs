// kind = "pass"
// stdout = "2 3 4 5 9 5 5 5\n"
// exit = 0
//
// An exclusive borrow written where a reborrow happens is borrowed *through*, so
// the binding stays live and reading it again is legal: two arguments of one call
// and two calls (`bump(r); bump(r);`), an explicit `&mut *r` twice, an argument
// whose expectation reaches the value through a tuple, a constructor and a struct
// literal, a returned reference, and a binding written at a reference type. Every
// value printed is distinct, so a copy that shared nothing would print a different
// number rather than compiling.
// ---
struct Seen<'a> {
    r: &'a mut i64,
}

fn bump(r: &mut i64) -> i64 {
    *r += 1;
    *r
}

fn widen<'a>(x: &'a mut i64) -> &'a i64 {
    x
}

fn pair(t: (&mut i64, i64)) -> i64 {
    *t.0 + t.1
}

fn held(s: Seen<'_>) -> i64 {
    *s.r
}

fn main() {
    let mut n = 1i64;
    let mut r = &mut n;
    let first = bump(r);
    let second = bump(r);
    let third = bump(&mut *r);
    let fourth = bump(&mut *r);
    let fifth = pair((r, 4));
    let sixth = held(Seen { r });
    let seventh = *widen(r);
    let eighth: &i64 = r;
    println!("{} {} {} {} {} {} {} {}", first, second, third, fourth, fifth, sixth, seventh, *eighth);
}
