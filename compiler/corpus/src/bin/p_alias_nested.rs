// An alias may name another alias declared below it: expansion is by fixpoint.
type Twice<T> = Pair<T>;
type Pair<T> = (T, T);

fn sum(q: Twice<i64>) -> i64 {
    q.0 + q.1
}

fn main() {
    let q: Twice<i64> = (3, 4);
    println!("{}", sum(q));
}
