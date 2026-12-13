// kind = "pass"
// stdout = "nested\nnested\nstep 0\nstep 1\n"
// exit = 0
//
// A statement-position `include!` splices a file's single expression into the
// block it is written in — a bare block, an `if` branch, a loop body — and the
// spliced expression reads the enclosing body's locals (`i` in `step {}`).
// ---
fn main() {
    {
        include!("body.rs");
    }
    let flag = true;
    if flag {
        include!("body.rs");
    }
    let mut i = 0;
    while i < 2 {
        include!("step.rs");
        i += 1;
    }
}
