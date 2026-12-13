// kind = "pass"
// stdout = "count 2\ndrop 1\ndrop 2\n"
// exit = 0
//
// An `Arc<Vec<S>>`'s block owns a vector, and the vector owns its buffer and the
// elements still in it. At the last strong handle the payload's own glue runs, and
// that glue is what releases the elements: freeing the buffer alone leaves every
// element's allocation behind (valgrind's leak check on the two-element
// program below read 8 bytes in 2 blocks definitely lost; rustc loses none, and
// 20,000 clone-and-drop rounds read 80,000 bytes in 20,000 blocks).
//
// The leak printed the right thing, which is why the pair matters and why this case
// is the output half of it: stdout here is rustc's, with or without the fix, so a
// `Vec` payload taken as a bare buffer is invisible to a corpus that only compares
// what a program says.
// ---
use std::sync::Arc;

struct S {
    b: Box<i32>,
}

impl Drop for S {
    fn drop(&mut self) {
        println!("drop {}", *self.b);
    }
}

fn main() {
    let mut inner: Vec<S> = Vec::new();
    inner.push(S { b: Box::new(1) });
    inner.push(S { b: Box::new(2) });
    let v = Arc::new(inner);
    let w = Arc::clone(&v);
    println!("count {}", Arc::strong_count(&w));
}
