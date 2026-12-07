struct P { n: i64 }
enum E { V(P) }
fn main() {
    let e = E::V(P { n: 1 });
    let r = &e;
    match r {
        E::V(p) => println!("{}", p.n),
    }
}
