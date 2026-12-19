// kind = "pass"
// stdout = "drop 2\nout 1\ndrop 1\n"
// exit = 0
//
// `H { n: .., m: .. }.n` moves a field out of a temporary. This build used to copy
// the field out with no per-field move state, so the copy and the base's glue would
// release `n` twice, and the read was refused by name. The release now walks the
// temporary's surviving fields — `m` prints once, here — and skips the field a move
// took, which is why the file's name still says `refused` and its row says `pass`.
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
