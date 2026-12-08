// kind = "pass"
// stdout = "dropped 1\nafter\nstill here\ndropped 2\n"
// exit = 0
//
// A wildcard cannot fail, so the `let`-`else` clause of a wildcard can never run, and the
// statement means what the same wildcard without a clause means: the value is
// evaluated and dropped where the statement ends, and a place is neither read nor
// moved. rustc warns that the pattern is irrefutable and runs it; this build
// refused to drop anything, so `dropped 1` went missing while every gate stayed
// green — no case wrote a wildcard with an `else`.
// ---
struct D(i64);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropped {}", self.0);
    }
}

fn main() {
    let _ = D(1) else { return; };
    println!("after");
    let d = D(2);
    let _ = d else { return; };
    println!("still here");
}
