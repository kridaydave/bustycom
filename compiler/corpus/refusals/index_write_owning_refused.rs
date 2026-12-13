struct S {
    name: String,
}

fn main() {
    let mut v: Vec<S> = Vec::new();
    v.push(S { name: String::from("first") });
    v[0] = S { name: String::from("second") };
    println!("{}", v.len());
}
