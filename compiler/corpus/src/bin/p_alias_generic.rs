// `type Pair<T> = (T, T);` is a generic alias: the argument is substituted at
// each use, in a signature and in a local annotation.
type Pair<T> = (T, T);

fn sum(pair: Pair<i64>) -> i64 {
    pair.0 + pair.1
}

fn main() {
    let p: Pair<i64> = (10, 32);
    println!("{}", sum(p));
    println!("{}", sum((1, 2)));
}
