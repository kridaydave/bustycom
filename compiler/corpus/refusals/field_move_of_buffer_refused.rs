struct Inner {
    name: String,
}

struct Outer {
    inner: Inner,
    m: i64,
}

fn main() {
    let o = Outer { inner: Inner { name: String::from("nested") }, m: 2 };
    let i = o.inner;
    println!("{} {}", i.name, o.m);
}
