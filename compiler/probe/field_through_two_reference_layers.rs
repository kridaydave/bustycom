// A field reads through every reference layer: one layer in a local, two and
// three layers in a parameter, and a tuple behind two.
struct Pair { a: i64, b: i64 }
fn one(p: &Pair) -> i64 { p.b }
fn two(pp: &&Pair) -> i64 { pp.b }
fn three(ppp: &&&Pair) -> i64 { ppp.b }
fn tuple(pair: &&(i64, i64)) -> i64 { pair.1 }
fn main() {
    let p = Pair { a: 11, b: 22 };
    let r = &p;
    let rr = &r;
    println!("{} {}", r.b, rr.b);
    println!("{} {} {}", one(&p), two(&r), three(&rr));
    let t = (33i64, 44i64);
    let tr = &t;
    println!("{}", tuple(&tr));
}
