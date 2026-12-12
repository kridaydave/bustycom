// A type alias applied to the wrong number of arguments: rustc's E0107.
type Pair<T> = (T, T);

fn f(p: Pair<i64, i64>) {
    let _ = p;
}

fn main() {}
