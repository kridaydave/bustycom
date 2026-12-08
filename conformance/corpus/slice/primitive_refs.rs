// kind = "pass"
// stdout = "7\n42\n1 1\n4 true\n"
// exit = 0
// ---
// A reference to a primitive where real code passes scalars by reference: a
// parameter, a return, a `&mut` write through the caller's binding, two arguments
// compared, and a struct field borrowed out of a place.
struct Pair {
    a: u8,
    b: bool,
}

fn head(s: &[u8]) -> &u8 {
    s.get(0).unwrap_or(&0)
}

fn bump(v: &mut i64) {
    *v = *v + 2;
}

fn same(a: &u8, b: &u8) -> bool {
    *a == *b
}

fn field(p: &Pair) -> &u8 {
    &p.a
}

fn main() {
    let table = [7u8, 8, 9];
    let r: &u8 = head(&table);
    println!("{}", *r);
    let mut n: i64 = 40;
    bump(&mut n);
    println!("{}", n);
    let x: u8 = 5;
    let y: u8 = 5;
    println!("{} {}", if same(&x, &y) { 1 } else { 0 }, if *r > 5 { 1 } else { 0 });
    let p = Pair { a: 4, b: true };
    let fb: &u8 = field(&p);
    println!("{} {}", *fb, p.b);
}
