fn main() {
    let said = true;
    if said {
        println!("the then arm runs");
    } else {
        return;
    }
    let a: i8 = 100;
    let b: i8 = 100;
    let sum = a + b;
    println!("{}", sum);
}
