// `std::sync` ships as a module with the lock types in it, and `Condvar` is not one of
// them: a condition variable's three operations are a name and a `wait` that parks the
// calling thread until a notify wakes it, and this build has no thread to park and no
// futex to be woken from. `notify_one` and `notify_all` with no waiter are no-ops in
// rustc too, so a `Condvar` here would be a type whose whole substance is the method it
// cannot have — refused at the import, with the module named, rather than shipped as
// the shape of one. rustc accepts the program and prints `done`.
use std::sync::Condvar;

fn main() {
    let c = Condvar::new();
    c.notify_all();
    println!("done");
}
