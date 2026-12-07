struct P { x: i32 }
fn f(p: P) -> i32 {
    match p {
        P { x } => x,
    }
}
fn main() { println!("{}", f(P { x: 1 })); }
