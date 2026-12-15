// kind = "pass"
// stdout = "[3, 1, 4, 1]\n[6, 2, 8, 2]\n9\n3\n24\n[8, 7]\n[1, 4, 1]\n"
// exit = 0
//
// `cloned` and `copied` are the adapters that take the value out of `iter()`'s
// `&T` item, which is the item this build hands as well: the step reads the value
// through the address, and both compose with what comes after them, which is how a
// chain that needs an owned value is written. An item that is already a value is
// rustc's `expected `&_, found `T`` and is refused.`
// ---
fn main() {
    let a: [i64; 4] = [3, 1, 4, 1];

    let taken: Vec<i64> = a.iter().cloned().collect();
    println!("{:?}", taken);

    let doubled: Vec<i64> = a.iter().copied().map(|x| x * 2).collect();
    println!("{:?}", doubled);

    println!("{}", a.iter().cloned().sum::<i64>());
    println!("{}", a.iter().copied().filter(|x| x % 2 == 1).count());

    let v: Vec<i64> = vec![7, 8];
    println!("{}", a.iter().cloned().sum::<i64>() + v.iter().cloned().sum::<i64>());

    println!("{:?}", v.iter().copied().rev().collect::<Vec<i64>>());
    println!("{:?}", a.iter().cloned().rev().take(3).collect::<Vec<i64>>());
}
