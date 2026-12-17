// kind = "pass"
// stdout = "true\ntrue\n"
// exit = 0
// notes = "`thread::current().id()` answers a `ThreadId` that is `Copy` and `PartialEq`, and two calls on one thread answer equal ids."
// ---
//
// `syn`'s `ThreadBound` stores one of these and compares a fresh one against it,
// so the identity has to be copyable and equal for equal threads. This build's
// threads are the kernel's, so the id is the `pthread_t` the call runs on: two
// readings on the main thread are one id, and the copy a third binding holds is
// that id too.
use std::thread;
use std::thread::ThreadId;

fn main() {
    let first: ThreadId = thread::current().id();
    let copy = first;
    let second = thread::current().id();
    println!("{}", first == copy);
    println!("{}", copy == second);
}
