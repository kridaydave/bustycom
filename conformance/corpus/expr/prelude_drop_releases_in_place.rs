// kind = "pass"
// stdout = "drop a\nafter drop a\ndrop b\nafter drop b\nend body\ndrop c\n"
// exit = 0
//
// `drop(x)` and `std::mem::drop(x)` release the value **where the call is**, not
// at the end of the block: rustc runs the destructor at the call, so the print
// order here is the one rustc prints. The two spellings are interleaved in one
// program on purpose — the same ordering has to come out of the bare prelude name
// and the path, which are two different resolutions of one function.
// ---
struct P(&'static str);

impl Drop for P {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let a = P("a");
    let b = P("b");
    drop(a);
    println!("after drop a");
    let c = P("c");
    std::mem::drop(b);
    println!("after drop b");
    println!("end body");
}
