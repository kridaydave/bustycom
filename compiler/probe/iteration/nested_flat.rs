// A chain inside a chain: rows of pairs flattened, mapped and counted.
fn main() {
    let rows = [[1, 2], [3, 4], [5, 6]];
    let pairs: Vec<(i32, i32)> = rows
        .iter()
        .flat_map(|r| r.iter().map(|n| *n))
        .zip(1..=6)
        .collect();
    println!("{:?}", pairs);
    let total: i32 = pairs.iter().map(|(a, b)| a + b).sum();
    println!("{total}");
}
