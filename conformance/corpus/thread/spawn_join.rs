// kind = "pass"
// stdout = "joined=42\ncaptured=7\nmain\nchild\nslow=9\npar=true\nslept=true\n"
// exit = 0
// notes = "`thread::spawn` on a real OS thread: the value crosses back through `join`, a capture crosses forward, and the printing order proves the thread body did not run inline."
// ---
//
// One thread per shape, cheapest first: a closure capturing nothing, one that
// carries a value in, one that sleeps — and the sleep is what makes this case
// worth its row. `main` prints before it joins, and the child prints only after
// its own 150 ms sleep, so the two lines come out `main` then `child` only if the
// body really ran on another thread. A `spawn` that called the closure inline
// would print `child` first and this case would fail on the order, not on a value.
//
// `available_parallelism` is a count, so the case asks only whether it is one:
// `Some`/`Ok` on every host this runs on, and a non-zero number on all of them.
use std::thread;
use std::time::Duration;

fn main() {
    let doubled = thread::spawn(|| 21 * 2);
    println!("joined={}", doubled.join().unwrap());

    let base = 5;
    let captured = thread::spawn(move || base + 2);
    println!("captured={}", captured.join().unwrap());

    let slow = thread::spawn(|| {
        thread::sleep(Duration::from_millis(150));
        println!("child");
        9
    });
    println!("main");
    println!("slow={}", slow.join().unwrap());

    match thread::available_parallelism() {
        Ok(count) => println!("par={}", count.get() > 0),
        Err(_) => println!("par=false"),
    }

    thread::sleep(Duration::from_millis(1));
    println!("slept=true");
}
