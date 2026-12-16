// An iterator consumed in pieces: two `next` calls, then the rest in a loop.
fn main() {
    let mut it = vec![10, 20, 30, 40].into_iter();
    let first = it.next();
    let second = it.next();
    println!("{:?} {:?}", first, second);
    let mut rest = 0;
    for n in it {
        rest += n;
    }
    println!("{rest}");
    let mut chars = "abcd".chars();
    println!("{:?} {:?}", chars.next(), chars.collect::<String>());
}
