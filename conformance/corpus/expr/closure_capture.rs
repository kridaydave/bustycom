// kind = "pass"
// stdout = "4\n8\n8\n"
// exit = 0
//
// A closure that reads its captures is `Fn`, and one that writes them is
// `FnMut`: the environment holds the address of the place, so two calls see the
// second write.
// ---
fn main() {
    let mut count = 0;
    let step = 3;
    let mut bump = |x: i64| {
        count = count + x + step;
        count
    };
    println!("{}", bump(1));
    println!("{}", bump(1));
    println!("{}", count);
}
