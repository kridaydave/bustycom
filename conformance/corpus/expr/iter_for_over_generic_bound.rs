// kind = "pass"
// stdout = "6 3\n"
// exit = 0
//
// `for x in it` where `it: I: IntoIterator` — the loop every `Extend` and
// `FromIterator` body in `proc-macro2` writes (`for stream in streams`,
// `for x in iter`). The loop's own probe (`it.into_iter()`) recorded the read of
// the by-value parameter and the real read of `it` then met that record, so the
// loop was refused `E0382 use of moved value` for a binding nothing had moved.
// ---
fn total<I: IntoIterator<Item = i64>>(walk: I) -> i64 {
    let mut sum = 0;
    for value in walk {
        sum += value;
    }
    sum
}

fn count<I: IntoIterator<Item = i64>>(walk: I) -> i64 {
    let mut seen = 0;
    for _ in walk {
        seen += 1;
    }
    seen
}

fn main() {
    println!("{} {}", total(vec![1i64, 2, 3]), count(vec![7i64, 8, 9]));
}
