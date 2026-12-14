// kind = "pass"
// stdout = "14\n60\n31\n2\n52\n32\n3115\n"
// exit = 0
//
// `fold` carries a value through every item: the accumulator is the initial
// value's own type, the closure takes `(accumulator, item)` in that order, and a
// chain above it runs whatever the accumulator sees. It is the consumer that
// makes `zip`'s and `enumerate`'s pairs useful, so both are folded here.
// ---
fn main() {
    let v: [i64; 5] = [3, 1, 4, 1, 5];

    println!("{}", v.into_iter().fold(0, |a, x| a + x));
    println!("{}", v.into_iter().fold(1, |a, x| a * x));

    let mut calls = 0;
    let stepped = v.into_iter().take(2).fold(0, |a, x| {
        calls = calls + 1;
        a * 10 + x
    });
    println!("{}", stepped);
    println!("{}", calls);

    println!("{}", v.into_iter().zip(v.into_iter()).fold(0, |a, p| a + p.0 * p.1));
    println!("{}", v.into_iter().enumerate().fold(0, |a, p| a + p.0 as i64 * p.1));
    println!("{}", v.into_iter().filter(|x| x % 2 == 1).fold(0, |a, x| a * 10 + x));
}
