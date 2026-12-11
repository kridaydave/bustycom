// A payload bound through a reference binds as that reference: `match &e`
// destructure `p` as `&P`, and reading `p.n` goes through it. This was a
// refusal ("a payload bound through a reference is not implemented") until
// the binding took the reference shape; a copied type still binds by value.
struct P { n: i64 }
enum E { V(P) }
fn main() {
    let e = E::V(P { n: 1 });
    let r = &e;
    match r {
        E::V(p) => println!("{}", p.n),
    }
}
