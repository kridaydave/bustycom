// kind = "pass"
// stdout = "0 10\n1 20\n2 30\npairs 3\nsum 60\n"
// exit = 0
//
// `enumerate`'s item is the pair `(usize, T)`: the adapter numbers the items from
// zero, the pair is read by `.0` and `.1`, and a chain of pairs collects into a
// `Vec<(usize, i64)>` that can be walked again. The loops below do not destructure
// the pair — `for (i, x) in …` is the `for` binding's half of this surface — so the
// pair is proved on its own, which keeps the two halves separate.
// ---
fn main() {
    let v: [i64; 3] = [10, 20, 30];
    for p in v.iter().enumerate() {
        println!("{} {}", p.0 as i64, p.1);
    }
    let w: Vec<i64> = vec![10, 20, 30];
    let pairs: Vec<(usize, i64)> = w.into_iter().enumerate().collect();
    let mut sum = 0i64;
    for q in pairs.iter() {
        sum = sum + q.1;
    }
    println!("pairs {}", pairs.len());
    println!("sum {}", sum);
}
