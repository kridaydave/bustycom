// kind = "pass"
// stdout = "3\n[11, 22, 33]\n[310, 220, 130]\n[110, 221, 332]\n6\n[1, 2, 3]\nSome((3, 30))\n12\n"
// exit = 0
//
// `zip`'s item is the pair `(left, right)`: the two sequences advance in
// lockstep, the walk stops when the shorter one runs out however much is left of
// the other, and the pair is read by `.0` and `.1`. It composes both ways — an
// `enumerate` above it makes a pair of a pair, a `rev` below it is the reversal
// that is paired — and the pair survives a `last()` into its `Option`.
// ---
fn dot(x: &[i64], y: &[i64]) -> i64 {
    x.iter().zip(y.iter()).map(|p| p.0 * p.1).sum()
}

fn main() {
    let a: [i64; 3] = [1, 2, 3];
    let b: [i64; 5] = [10, 20, 30, 40, 50];

    println!("{}", a.into_iter().zip(b.into_iter()).count());

    let sums: Vec<i64> = a.into_iter().zip(b.into_iter()).map(|p| p.0 + p.1).collect();
    println!("{:?}", sums);

    let reversed: Vec<i64> = a.into_iter().rev().zip(b.into_iter()).map(|p| p.0 * 100 + p.1).collect();
    println!("{:?}", reversed);

    let numbered: Vec<i64> = a.into_iter().zip(b.into_iter()).map(|p| p.0 * 100 + p.1).enumerate().map(|q| q.0 as i64 + q.1).collect();
    println!("{:?}", numbered);

    let mut total = 0i64;
    for p in b.into_iter().zip(a.into_iter()) {
        total = total + p.1;
    }
    println!("{}", total);

    println!("{:?}", b.into_iter().zip(a.into_iter()).map(|p| p.1).collect::<Vec<i64>>());
    println!("{:?}", a.into_iter().zip(b.into_iter()).last());

    println!("{}", dot(&[1, 2, 3], &[1, 1, 3]));
}
