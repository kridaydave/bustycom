// kind = "pass"
// stdout = "40\n333\n0\n99\n"
// exit = 0
//
// `for run in values.windows(k)`: every `k`-long run at every offset, so the
// walk's stride is one and its count is `n + 1 - k`. `widths` is 333 for three
// three-long runs — a stride of `k` would print `33` and a count of `n / k`
// would print `3`, so the value separates the shapes. A run longer than the
// sequence answers no turns, as rustc's does.
// ---
fn main() {
    let values: &[i64] = &[10, 20, 30, 40, 50];
    let mut steps = 0i64;
    for run in values.windows(2) {
        steps = steps + run[1] - run[0];
    }
    println!("{}", steps);
    let mut widths = 0i64;
    for run in values.windows(3) {
        widths = widths * 10 + run.len() as i64;
    }
    println!("{}", widths);
    let mut too_long = 0;
    for run in values.windows(9) {
        too_long += run.len();
    }
    println!("{}", too_long);
    let bytes: &[u8] = b"abcd";
    let mut pairs = 0;
    for run in bytes.windows(2) {
        if run[0] == b'b' {
            pairs += run[1] as i64;
        }
    }
    println!("{}", pairs);
}
