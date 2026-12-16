// A vector of vectors walked by row and by index, which is a table.
fn main() {
    let grid: Vec<Vec<i32>> = vec![vec![1, 2], vec![3, 4, 5]];
    let mut total = 0;
    let mut count = 0;
    for row in grid.iter() {
        for x in row.iter() {
            total += x;
            count += 1;
        }
    }
    println!("{} {} {}", total, count, grid.len());
    let last = &grid[1];
    println!("{} {}", last.len(), last[0]);
}
