// kind = "pass"
// stdout = "inserted len=4\n  a 1\n  x 9\n  b 2\n  c 3\ntaken 2\ndrop b 2\nremoved len=3\n  a 1\n  x 9\n  c 3\ndone\ndrop a 1\ndrop x 9\ndrop c 3\n"
// exit = 0
//
// The element here is wider than three words and owns a buffer, so the shift is
// more than a byte move: `insert` must carry the whole element — pointer, length
// and capacity — up one slot without leaving two owners of one buffer, and
// `remove` must hand the element it took to its binding while the tail closes over
// where it was. The `drop` lines are the count: four elements inserted, one removed
// and released where its binding died, three released with the vector, and no
// element released twice (which would print a line twice or abort the run).
// ---
struct D {
    name: String,
    n: i64,
}
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {} {}", self.name, self.n);
    }
}

fn show(tag: &str, v: &Vec<D>) {
    println!("{} len={}", tag, v.len());
    for d in v {
        println!("  {} {}", d.name, d.n);
    }
}

fn main() {
    let mut v: Vec<D> = Vec::new();
    v.push(D { name: String::from("a"), n: 1 });
    v.push(D { name: String::from("b"), n: 2 });
    v.push(D { name: String::from("c"), n: 3 });
    v.insert(1, D { name: String::from("x"), n: 9 });
    show("inserted", &v);
    {
        let taken = v.remove(2);
        println!("taken {}", taken.n);
    }
    show("removed", &v);
    println!("done");
}
