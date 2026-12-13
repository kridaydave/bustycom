// kind = "pass"
// stdout = "10\nmutex text\nnested\ndone\n"
// exit = 0
// ---
// A `Mutex` drops what it holds. The lock is one heap cell `Mutex::new` allocates
// and the value lives inside it, so the end of a binding's scope has to release
// the value and then the cell — and until it did, every one of them leaked whole.
//
// This case pins the value: the guard still reads the text and its length after the
// release was made to run, in a local and behind a struct field, and the program
// prints exactly what rustc prints. A free is invisible to stdout, so the release
// itself is pinned by `allocs == frees` under valgrind on the neighbouring loop
// (`402 allocs, 402 frees, in use at exit: 0 bytes in 0 blocks`; on master the same
// program read `402 allocs, 2 frees`, `8,000 (4,800 direct, 3,200 indirect) bytes in
// 200 blocks are definitely lost`).
use std::sync::Mutex;

struct Holder {
    cell: Mutex<String>,
}

fn main() {
    let cell = Mutex::new(String::from("mutex text"));
    {
        let guard = cell.lock().unwrap();
        println!("{}", (*guard).len());
        println!("{}", *guard);
    }
    let holder = Holder { cell: Mutex::new(String::from("nested")) };
    {
        let guard = holder.cell.lock().unwrap();
        println!("{}", *guard);
    }
    println!("done");
}
