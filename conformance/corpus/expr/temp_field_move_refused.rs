// kind = "refuse"
// code = "BUSTY002"
// stdout = "drop 2\nout 1\ndrop 1\n"
// exit = 0
//
// `H { n: .., m: .. }.n` moves a field out of a temporary. This build copies a field
// out and has no per-field move state, so the copy and the base's glue would release
// `n` twice: refused by name, exactly as the place form of the same read is.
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
    n: N,
    m: N,
}

fn main() {
    let out = H { n: N { id: 1 }, m: N { id: 2 } }.n;
    println!("out {}", out.id);
}
