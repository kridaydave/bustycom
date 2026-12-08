// The run-time bounds check: an index past the end panics with rustc's message
// and rustc's exit status (101). The index has to be one rustc cannot fold at
// compile time — a constant index past the end is refused by rustc's
// `unconditional_panic` lint before the program exists, which is the one place
// this build's behaviour differs and `compiler/corpus/README.md` names it.
fn main() {
    let a = [10, 20, 30];
    let mut i = 0;
    let mut sum = 0;
    while i < 3 {
        sum = sum + a[i];
        i = i + 1;
    }
    println!("{}", sum);

    let s = &a;
    println!("{}", s[0] + s[1] + s[2]);

    let mut j = 2;
    while j < 5 {
        println!("{}", a[j]);
        j = j + 1;
    }
}
