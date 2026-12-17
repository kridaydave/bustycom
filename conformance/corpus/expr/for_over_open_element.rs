// kind = "pass"
// stdout = "2 3\n[\"a\", \"b\"] [1, 2, 3]\n"
// exit = 0
// ---
// A `for` loop over a `Vec<T>` whose element is the body's own parameter: the loop
// binds the instantiation's element, so the body compiles once per instantiation.
// `proc-macro2` walks a `&Vec<T>` and a `&mut CharIndices` this way.
fn count<T>(v: &Vec<T>) -> usize {
    let mut n = 0;
    for item in v {
        let _ = item;
        n += 1;
    }
    n
}

fn copied<T: Clone>(v: &Vec<T>) -> Vec<T> {
    let mut out = Vec::new();
    for item in v {
        out.push(item.clone());
    }
    out
}

fn main() {
    let words = vec![String::from("a"), String::from("b")];
    let nums = vec![1u32, 2, 3];
    println!("{} {}", count(&words), count(&nums));
    println!("{:?} {:?}", copied(&words), copied(&nums));
}
