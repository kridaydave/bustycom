// The count a refusal prints is the count of the type at that line: this value
// nests two 80000-element instances and is 160000 elements to the backend.
struct P<T> {
    a: T,
    b: T,
}

struct Two<T> {
    p: T,
    r: T,
}

fn main() {
    let t = Two {
        p: P { a: [0i64; 40000], b: [1i64; 40000] },
        r: P { a: [2i64; 40000], b: [3i64; 40000] },
    };
    println!("{}", t.p.a[0]);
}
