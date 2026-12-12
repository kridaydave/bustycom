// `type Name = T;` names an existing type: a binding and a signature use it.
type Int = i64;

fn bump(value: Int) -> Int {
    value + 1
}

fn main() {
    let x: Int = 40;
    println!("{}", bump(x));
    println!("{}", x);
}
