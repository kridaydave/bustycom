// kind = "pass"
// stdout = "hi\n2 false 2\nh\n2\nhi\n'pad'\n3\ntrue 7\n[1, 2, 3] 3 Some(1)\ntrue\nfield\n2\n107\n3\n"
// exit = 0
//
// One deref worked and two did not: `let r = &s; let b = &r; b.as_str()` on a
// `String` refused `E0599 no method named `as_str` found for String`, where one
// reference answers. The methods that failed are the ones no impl row declares —
// `as_str`, `as_bytes`, `get`, `split`, a number's `count_ones`, an `Option`'s
// `is_some`, the `str` pair's `trim` — so the receiver has to reach the *value*:
// the checker reads a reference through one layer and answers those names from
// its own tables, and a chain of references over a builtin is now read through
// every layer, which is rustc's probe. `&&Box<i32>`'s `count_ones` is the same
// step over a box.
//
// The rows are rustc's bytes, and the last three are the neighbours the fix must
// leave alone: a user type's own `&self` method behind two references, an impl
// written `for &&Num` (clap's `_impls_*` markers are that shape, and rustc asks
// it on the receiver as written rather than on its pointee), and the box.
// ---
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

struct Named {
    name: String,
}

fn main() {
    let s = String::from("hi");
    let r = &s;
    let b = &r;
    println!("{}", b.as_str());
    println!("{} {} {}", b.len(), b.is_empty(), b.as_bytes().len());
    println!("{}", b.get(0..1).unwrap());
    println!("{}", b.split('i').count());
    let c = &b;
    println!("{}", c.as_str());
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
    let v: Vec<u8> = vec![1, 2, 3];
    let vr = &v;
    let vb = &vr;
    println!("{:?} {} {:?}", vb.as_slice(), vb.len(), vb.first());
    let ch = 'a';
    let chr = &ch;
    let chb = &chr;
    println!("{}", chb.is_ascii());
    let named = Named { name: String::from("field") };
    let fr = &named.name;
    let fb = &fr;
    println!("{}", fb.as_str());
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
