// kind = "pass"
// stdout = "deduped len=4\n  bb\n  cc\n  bb\n  cc\nints 3 1 2 3\n"
// exit = 0
//
// `dedup` keeps the first element of each run of equal neighbours and drops the
// rest, closing the survivors up in place. Its comparison is the runtime's one
// element-equality rule, the one a vector-to-vector comparison walks too: byte
// equality for a number, the two words of a text for a `String`. The `String` run
// is the one that can free a buffer twice if the survivor and the duplicate are
// confused.
// ---
fn show(tag: &str, v: &Vec<String>) {
    println!("{} len={}", tag, v.len());
    for s in v {
        println!("  {}", s.as_str());
    }
}

fn main() {
    let mut v: Vec<String> = Vec::new();
    v.push(String::from("bb"));
    v.push(String::from("bb"));
    v.push(String::from("cc"));
    v.push(String::from("bb"));
    v.push(String::from("bb"));
    v.push(String::from("cc"));
    v.push(String::from("cc"));
    v.dedup();
    show("deduped", &v);
    let mut n: Vec<i64> = Vec::new();
    n.push(1);
    n.push(1);
    n.push(2);
    n.push(2);
    n.push(2);
    n.push(3);
    n.dedup();
    println!("ints {} {} {} {}", n.len(), n[0], n[1], n[2]);
}
