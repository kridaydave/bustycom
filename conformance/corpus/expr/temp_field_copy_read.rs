// kind = "pass"
// stdout = "drop 1\nout 5\nv 9\ndrop 2\n"
// exit = 0
//
// A field read off a temporary copies the field out, and the rest of the temporary is
// released at the end of that statement — before the next one runs. rustc drops it
// there too: a `Copy` field read leaves the owning sibling to the base's glue.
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

struct P {
    k: i64,
    b: Box<i64>,
}

fn main() {
    let out = H { k: 5, m: N { id: 1 } }.k;
    println!("out {}", out);
    let late = N { id: 2 };
    let v = P { k: 9, b: Box::new(4) }.k + late.id - late.id;
    println!("v {}", v);
}
