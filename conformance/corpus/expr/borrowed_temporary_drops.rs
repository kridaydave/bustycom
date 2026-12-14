// kind = "pass"
// stdout = "2\ndrop\nend\n"
// exit = 0
//
// A borrowed temporary's slot owns what it holds, so the statement that built the
// slot releases it. `take(&Noisy(String::from("hi")))` allocates a buffer the
// callee reads only for the length of the call; a slot nothing releases loses it —
// valgrind read "definitely lost: 2 bytes in 1 block" on this program, and the
// wrapper's `Drop` never ran — which is a wrong program that prints the right
// answer. rustc prints the drop line at the end of the statement, before `end`, and
// so does this build now.
// ---
struct Noisy(String);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop");
    }
}

fn take(n: &Noisy) -> usize {
    n.0.len()
}

fn main() {
    println!("{}", take(&Noisy(String::from("hi"))));
    println!("end");
}
