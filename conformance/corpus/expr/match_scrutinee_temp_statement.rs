// kind = "pass"
// stdout = "seven\ndropD 7\nthree\ndropH 9\nfive\ndropD 5\ndropD 1\nearly 41\nturn 1\ndropD 1\nend 1\ndropD 2\ninner\ndropD 9\nbetween\ndropD 8\nafter\n"
// exit = 0
//
// A temporary projected into a `match` scrutinee lives until the end of the
// enclosing statement, not until the read that copies a value out of it: `match
// D(7).0 { … }` keeps the `D(7)` through the arm bodies and releases it after
// them, so `dropD 7` follows `seven` and not the other way round. The same holds
// for a field read off a temporary that owns a buffer (`three`, then `dropH 9`), a
// method call on a temporary receiver (`five`, then `dropD 5`), a temporary built
// by a `return` inside the statement (`dropD 1` before `early 41`), a `break` out
// of a loop from within an arm (`dropD 2` once, on the way out), and a `match`
// nested in an arm (`dropD 9`, `between`, `dropD 8` — the inner statement's
// temporary first).
//
// Each shape is released exactly once: a second release of any of them prints its
// line twice, and on the `Box`-owning `H` a second `free` aborts the program, which
// this case's exit status would report as a signal rather than as `0`.
//
// On master every one of the six drops that a statement's end releases printed at
// the read instead — `dropD 7` ahead of `seven`, `dropD 5` ahead of `five`, and
// both `dropD 8` and `dropD 9` after the loop had finished — which is the order
// TBE-370 was filed for.
// ---
struct D(u32);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropD {}", self.0);
    }
}

impl D {
    fn get(&self) -> u32 {
        self.0
    }
}

struct H {
    inner: u32,
    tail: Box<u32>,
}

impl Drop for H {
    fn drop(&mut self) {
        println!("dropH {}", *self.tail);
    }
}

fn mk(n: u32) -> D {
    D(n)
}

fn mkh() -> H {
    H { inner: 3, tail: Box::new(9) }
}

fn early() -> u32 {
    match mk(1).0 {
        1 => return 41,
        _ => {}
    }
    0
}

fn main() {
    match D(7).0 {
        7 => println!("seven"),
        _ => println!("other"),
    }
    match mkh().inner {
        3 => println!("three"),
        _ => println!("no"),
    }
    match mk(5).get() {
        5 => println!("five"),
        _ => println!("no"),
    }
    println!("early {}", early());
    let mut i = 0;
    loop {
        i = i + 1;
        match mk(i).0 {
            2 => break,
            _ => println!("turn {}", i),
        }
        println!("end {}", i);
    }
    match mk(8).0 {
        _ => {
            match mk(9).0 {
                _ => println!("inner"),
            }
            println!("between");
        }
    }
    println!("after");
}
