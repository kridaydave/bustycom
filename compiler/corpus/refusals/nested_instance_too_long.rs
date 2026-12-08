// Two instances nest in one value and one of them is over the bound: the refusal
// is one diagnostic at the line that built the value.
struct P<T> {
    a: T,
    b: T,
}

struct Q<T> {
    p: T,
}

fn main() {
    let q = Q { p: P { a: [0i64; 40000], b: [1i64; 40000] } };
    println!("{}", q.p.a[0]);
}
