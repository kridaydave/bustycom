// kind = "pass"
// stdout = "5\ndrop 1\ng\nf 5 10\n15\ndrop 2\ng\ndrop 3\nx 15\nfive\ndrop 4\ndrop 6\ndrop 7\ntwo 3\n"
// exit = 0
//
// A temporary's base is released at the end of the statement that reads it, not
// where the field is read: the value the statement computes comes first, and two
// temporaries in one statement drop newest first. rustc's order in every shape
// here — a call argument, an argument beside another call, a `+` operand, a
// `match` scrutinee, and two reads in one expression.
// ---
struct N {
    id: i64,
}

impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct H {
    k: i64,
    m: N,
}

fn g() -> i64 {
    println!("g");
    10
}

fn f(a: i64, b: i64) -> i64 {
    println!("f {} {}", a, b);
    a + b
}

fn main() {
    println!("{}", H { k: 5, m: N { id: 1 } }.k);
    println!("{}", f(H { k: 5, m: N { id: 2 } }.k, g()));
    let x = H { k: 5, m: N { id: 3 } }.k + g();
    println!("x {}", x);
    match (H { k: 5, m: N { id: 4 } }.k) {
        5 => println!("five"),
        _ => println!("other"),
    }
    let two = H { k: 1, m: N { id: 7 } }.k + H { k: 2, m: N { id: 6 } }.k;
    println!("two {}", two);
}
