// kind = "pass"
// stdout = "written alpha\nwritten beta\nboth open\nfirst closed\nsecond still reads beta\na after drop alpha\nb after drop beta\ncount 2\n"
// exit = 0
// notes = "Two `File`s open at once: dropping the first closes its own descriptor and only that one, the second still reads through its handle afterwards, and a file read back through a fresh handle after every `File` was dropped still holds what was written."
// ---
//
// The ordering half of a destructor that closes a descriptor. A `Drop` that closes
// the wrong number, or closes a number a `Read` or `Write` still holds, is a
// use-after-close, and neither shows up in a leak count: the program keeps running
// and reads someone else's bytes or fails with `EBADF` a few statements later.
//
// So three facts are pinned in order. Two handles are open at once and one is
// dropped while the other is idle; the survivor must still read its own file,
// which fails if the destructor closed a shared or recycled number rather than the
// field it was handed. Then every handle is gone and each file is read back through
// a fresh one, which fails if the destructor closed the descriptor before the last
// `write`'s bytes reached the kernel — `write` is one unbuffered call here, so the
// bytes are already the kernel's and the read must find them. And the count at the
// end is what a `read_dir` walk sees, which is the one descriptor this case keeps
// open on purpose.
use std::fs;
use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::result::Result;
use std::str;

const BASE: &str = "conformance-file-drop-order";

/// The text at `path`, read through a handle this function opens and drops itself.
fn text_at(path: &str) -> String {
    let mut buffer = [0u8; 64];
    match File::open(path) {
        Result::Ok(mut file) => match file.read(&mut buffer) {
            Result::Ok(0) => String::from(""),
            Result::Ok(count) => match str::from_utf8(&buffer[0..count]) {
                Result::Ok(text) => String::from(text),
                Result::Err(_) => String::from("(not text)"),
            },
            Result::Err(_) => String::from("(read failed)"),
        },
        Result::Err(_) => String::from("(open failed)"),
    }
}

fn main() {
    let _ = fs::remove_dir_all(BASE);
    let _ = fs::create_dir(BASE);
    let first_path = "conformance-file-drop-order/first.txt";
    let second_path = "conformance-file-drop-order/second.txt";

    // One unbuffered `write` per handle, and the handle is dropped at the end of
    // the arm: nothing is left in a buffer for the destructor to lose.
    match File::create(first_path) {
        Result::Ok(mut file) => match file.write("alpha".as_bytes()) {
            Result::Ok(_) => println!("written alpha"),
            Result::Err(_) => println!("write failed"),
        },
        Result::Err(_) => return,
    }
    match File::create(second_path) {
        Result::Ok(mut file) => match file.write("beta".as_bytes()) {
            Result::Ok(_) => println!("written beta"),
            Result::Err(_) => println!("write failed"),
        },
        Result::Err(_) => return,
    }

    // Both handles open at once, then the first one is dropped while the second is
    // idle. If the destructor closed anything but its own descriptor, the read
    // below reads the wrong file or answers an error.
    let mut first = match File::open(first_path) {
        Result::Ok(file) => Some(file),
        Result::Err(_) => return,
    };
    let mut second = match File::open(second_path) {
        Result::Ok(file) => file,
        Result::Err(_) => return,
    };
    match first {
        Some(_) => println!("both open"),
        None => {}
    }
    first = None;
    println!("first closed");

    let mut buffer = [0u8; 64];
    match second.read(&mut buffer) {
        Result::Ok(count) => match str::from_utf8(&buffer[0..count]) {
            Result::Ok(text) => println!("second still reads {}", text),
            Result::Err(_) => println!("second read not text"),
        },
        Result::Err(_) => println!("second read failed"),
    }

    // Every handle is gone; each file is read back through a fresh one.
    println!("a after drop {}", text_at(first_path));
    println!("b after drop {}", text_at(second_path));

    let mut count = 0;
    match fs::read_dir(BASE) {
        Result::Ok(entries) => {
            for entry in entries {
                match entry {
                    Result::Ok(_) => count = count + 1,
                    Result::Err(_) => {}
                }
            }
        }
        Result::Err(_) => {}
    }
    println!("count {}", count);

    let _ = fs::remove_dir_all(BASE);
}
