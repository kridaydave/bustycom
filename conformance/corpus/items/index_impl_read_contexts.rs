// kind = "pass"
// stdout = "5\n7\ntrue\nhi\n2\nlonger\n"
// exit = 0
//
// What a read of `s[i]` is in each context rustc has one: a formatting argument, an
// arithmetic operand, a comparison operand, a method's receiver on an output that
// owns its text, and the same output formatted.
//
// The two halves are two rules. A `Copy` output is read *by value* everywhere, so
// `s[0] + 1` and `s[0] == 5` compare the number rustc compares — the borrow a read
// context gives is taken only where the copy is the thing that cannot be made. An
// output that owns a buffer takes the call's own `&Self::Output` instead, which is
// why `t[0].len()` and `format!("{}", t[0])` read the string the map holds rather
// than a second owner of its bytes.
// ---
use std::ops::Index;

struct N(Vec<i64>);

impl Index<usize> for N {
    type Output = i64;

    fn index(&self, at: usize) -> &Self::Output {
        &self.0[at]
    }
}

struct T(Vec<String>);

impl Index<usize> for T {
    type Output = String;

    fn index(&self, at: usize) -> &Self::Output {
        &self.0[at]
    }
}

fn main() {
    let n = N(vec![5, 6]);
    println!("{}", n[0]);
    println!("{}", n[1] + 1);
    println!("{}", n[0] == 5);
    let t = T(vec![String::from("hi"), String::from("longer")]);
    println!("{}", t[0]);
    println!("{}", t[0].len());
    println!("{}", t[1]);
}
