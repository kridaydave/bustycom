// kind = "pass"
// stdout = "empty\nmore\n2 3\n0 0 1\n"
// exit = 0
//
// TLDR: `Vec::new()` with no annotation takes its element from the use that
// constrains it, and a read written *before* that use answers with the slot rather
// than refusing. Nothing defaults it: the third vector below is never constrained in
// this case, and the refusal case `vec_new_never_constrained` pins that by name.
//
// `proc-macro2`'s `token_stream` is the shape: the vector is made at the top of the
// function, a `match stack.last()` reads it inside the loop, and the element is only
// written when the first `push` runs. A rule that reads the pushed value forward from
// the `let` cannot see it, and one that replays the read after the push cannot type
// the read at all, because the value the push takes is built from a binding declared
// between the two.
//
// The second half pins the other half of the rule: `len()` and `capacity()` are uses
// that do not constrain, so the element is still open when they answer, and the third
// use — the `push` of a `char` — is what types the vector. `w.len()` is 1 and not 3,
// which is what proves the two earlier uses settled nothing and invented no element.
// ---
fn main() {
    let mut v = Vec::new();
    let mut n = 0u8;
    while n < 2 {
        match v.last() {
            Some(_) => println!("more"),
            None => println!("empty"),
        }
        v.push(n * 3);
        n += 1;
    }
    println!("{} {}", v.len(), v[1]);
    let mut w = Vec::new();
    let a = w.len();
    let b = w.capacity();
    w.push('q');
    println!("{} {} {}", a, b, w.len());
}
