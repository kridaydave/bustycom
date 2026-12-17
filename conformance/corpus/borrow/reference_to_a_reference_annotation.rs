// kind = "pass"
// stdout = "7\n2 7\n2 [\"a\", \"bc\"]\n[(0, \"a\"), (1, \"bc\")]\n4\n"
// exit = 0
//
// ---
// `&&T`, written as two references rather than as `& &T`: the lexer reads the
// joint pair as one token, and the fast body parser had no arm for it in a type
// position — every body that annotated a binding `&&…` was handed to `syn` and
// never reached the fast tree, which `every_corpus_body_parses_the_same_both_ways`
// holds this file to.
//
// The rows are the positions a type is read in: a `let` annotation
// (`let r: &&i32 = &xr`), a closure parameter (`|p: &&str|`), and the arguments of
// a generic one (`Vec<&&str>`, `Vec<(usize, &&str)>`). The pointee is read through
// twice in each: the reading is what a reference to a reference is.
fn main() {
    let x = 7i32;
    let xr = &x;
    let r: &&i32 = &xr;
    println!("{}", **r);

    let s = "hi";
    let f = |p: &&str| p.len();
    let g = |q: &&i32| **q;
    println!("{} {}", f(&s), g(&xr));

    let words: Vec<&str> = vec!["a", "bc"];
    let all: Vec<&&str> = words.iter().collect();
    let pairs: Vec<(usize, &&str)> = words.iter().enumerate().collect();
    println!("{} {:?}", all.len(), all);
    println!("{:?}", pairs);

    let n = 4i32;
    let nr = &n;
    let nn: &&i32 = &nr;
    let nnn: &&&i32 = &nn;
    println!("{}", ***nnn);
}
