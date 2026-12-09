// kind = "pass"
// stdout = "2\n2\n0\n"
// exit = 0
//
// A reference to a container is a reference to the type the checker knows:
// `&mut Vec<i64>` takes a `push`, `&Vec<i64>` reads a length, and `&Option<i64>`
// is asked whether it holds a value.
// ---
fn fill(out: &mut Vec<i64>, n: i64) {
    let mut i = 0;
    while i < n {
        out.push(i + 1);
        i = i + 1;
    }
}

fn len_of(xs: &Vec<i64>) -> usize {
    xs.len()
}

fn present(o: &Option<i64>) -> bool {
    o.is_some()
}

fn main() {
    let mut xs: Vec<i64> = Vec::new();
    fill(&mut xs, 2);
    println!("{}", xs.len());
    println!("{}", len_of(&xs));
    let some: Option<i64> = Some(1);
    println!("{}", present(&some) as i64 - 1);
}
