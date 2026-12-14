// kind = "pass"
// stdout = "2 2 20 30\n1 3\n20 40 1\n0 4\n4 0\n70\n"
// exit = 0
//
// `[T]::split_at` on an element that is not a byte: the cut composes the base
// place with an absolute index, so the two halves are subslices of whatever the
// receiver holds. Master answered `BUSTY002` for every non-byte element type —
// the clause sat inside the byte-slice arm, where only `starts_with` and
// `strip_prefix` had any reason to be.
// ---
// halves
fn halves(s: &[i64]) -> (usize, usize) {
    let (a, b) = s.split_at(1);
    (a.len(), b.len())
}

fn main() {
    let values: &[i64] = &[10, 20, 30, 40];
    let (head, tail) = values.split_at(2);
    println!("{} {} {} {}", head.len(), tail.len(), head[1], tail[0]);
    let (left, right) = halves(values);
    println!("{} {}", left, right);
    let tail_view = &values[1..];
    let (front, back) = tail_view.split_at(2);
    println!("{} {} {}", front[0], back[0], back.len());
    let (none, all) = values.split_at(0);
    println!("{} {}", none.len(), all.len());
    let (all2, none2) = values.split_at(4);
    println!("{} {}", all2.len(), none2.len());
    println!("{}", values.split_at(2).1.iter().sum::<i64>());
}
