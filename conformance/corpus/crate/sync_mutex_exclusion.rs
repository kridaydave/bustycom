// kind = "pass"
// stdout = "1\ntrue\ntrue\n5\n"
// exit = 0
//
// A `Mutex::lock` that hands out the value without taking anything is a lock with
// no exclusion, and stdout cannot see the difference until two holds interleave.
// `try_lock` is the observation that needs no second thread: the same program
// holding the guard asks for the lock again, and rustc's answer is `WouldBlock`
// because the word is taken, not because a thread owns it. So `true` on the third
// line is exclusion, and the `true` that follows is the guard's scope giving the
// word back — a lock that never took one prints `false` on both.
// ---
use std::sync::Mutex;

fn main() {
    let cell = Mutex::new(1i64);
    {
        let guard = cell.lock().unwrap();
        println!("{}", *guard);
        println!("{}", cell.try_lock().is_err());
    }
    println!("{}", cell.try_lock().is_ok());
    {
        let mut write = cell.lock().unwrap();
        *write = 5;
    }
    println!("{}", *cell.lock().unwrap());
}
