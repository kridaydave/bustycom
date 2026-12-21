// One deref worked and two did not: `let r = &s; let b = &r; b.as_str()` on a
// `String` refused `E0599 no method named `as_str` found for String`. The names
// that failed are the ones no impl row declares — `as_str`, `as_bytes`, `get`,
// `split`, a number's `count_ones`, an `Option`'s `is_some`, the `str` pair's
// `trim` — so the receiver has to reach the *value*: the checker reads a
// reference through one layer and answers those from its own tables, and a chain
// of references over a builtin (or over a box, whose `(*b)` is the step) is now
// read through every layer, which is rustc's probe. The user type at the end is
// not read through: an impl may be written `for &&Num`, and rustc asks that
// candidate on the receiver as written.
trait Show {
    fn show(&self) -> i32;
}

impl Show for &&Num {
    fn show(&self) -> i32 {
        self.0 + 100
    }
}

struct Num(i32);

impl Num {
    fn bump(&self) -> i32 {
        self.0 + 1
    }
}

fn main() {
    let s = String::from("hi");
    let r = &s;
    let b = &r;
    println!("{} {} {}", b.as_str(), b.get(0..1).unwrap(), b.as_bytes().len());
    let c = &b;
    println!("{}", c.split('i').count());
    let t = "  pad  ";
    let tr = &t;
    let tb = &tr;
    println!("'{}'", tb.trim());
    let n = 41i32;
    let nr = &n;
    let nb = &nr;
    println!("{}", nb.count_ones());
    let o = Some(7);
    let or = &o;
    let ob = &or;
    println!("{} {}", ob.is_some(), ob.unwrap());
    let num = Num(1);
    let num_r = &num;
    let num_b = &num_r;
    println!("{}", num_b.bump());
    let shown = Num(7);
    let shown_r = &shown;
    let shown_b = &shown_r;
    println!("{}", shown_b.show());
    let x = Box::new(41i32);
    let xr = &x;
    let xb = &xr;
    println!("{}", xb.count_ones());
}
