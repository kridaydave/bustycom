// kind = "pass"
// stdout = "held 8\nheld 0\nheld moved 0\nopened 4000\n"
// exit = 0
// notes = "A `File`'s descriptor is given back when the value is dropped: eight held at once read as eight, dropping them reads as none, a `File` that came out of a `Result` is closed at the end of its own binding, and a loop that opens four thousand files completes where a leak exhausts the descriptor table first."
// ---
//
// `File` used to own nothing at all: the struct was a descriptor and nothing
// closed it, so every `open` a program made leaked until the process ended. The
// observable here is not speed. `held` counts the descriptors this process has
// open by asking `stat` about each `/proc/self/fd/<n>`, and the loop opens four
// thousand files — past the usual thousand-entry table and past any `ulimit -n` a
// run is likely to carry — so a build that does not close leaks its way to
// `EMFILE` and reports a smaller count than rustc.
//
// Eight are held at once before any is dropped, which is the case that says the
// census can see a descriptor at all: a census that read zero on both sides would
// pass the two "none" lines without proving anything. The reading after it is taken
// once a `File` has come out of a `Result`, which is closed when its own binding
// ends and not when the `Result` it came out of is dropped: a build that closed
// that payload twice would hand a live descriptor back to the kernel, and the
// count would read short here.
use std::fs;
use std::fs::File;
use std::fs::metadata;
use std::io::Read;
use std::path::Path;
use std::result::Result;

const BASE: &str = "conformance-file-drop-loop";

/// Every descriptor this process has open, up to 64: `/proc/self/fd/<n>` exists
/// exactly while `n` is open, and `stat` on it opens nothing of its own.
fn held() -> i64 {
    let mut count = 0;
    let mut fd = 0;
    while fd < 64 {
        let text = format!("{}", fd);
        let path = Path::new("/proc/self/fd").join(text.as_str());
        match metadata(&path) {
            Result::Ok(_) => count = count + 1,
            Result::Err(_) => {}
        }
        fd = fd + 1;
    }
    count
}

fn main() {
    let _ = fs::remove_dir_all(BASE);
    let _ = fs::create_dir(BASE);
    let path = "conformance-file-drop-loop/a.txt";
    let _ = fs::write(path, "x");

    let before = held();

    {
        let mut files: Vec<File> = Vec::new();
        let mut opened = 0;
        while opened < 8 {
            match File::open(path) {
                Result::Ok(file) => files.push(file),
                Result::Err(_) => {}
            }
            opened = opened + 1;
        }
        println!("held {}", held() - before);
    }
    println!("held {}", held() - before);

    {
        let mut file = match File::open(path) {
            Result::Ok(file) => file,
            Result::Err(_) => return,
        };
        let mut buffer = [0u8; 4];
        match file.read(&mut buffer) {
            Result::Ok(_) => {}
            Result::Err(_) => {}
        }
    }
    println!("held moved {}", held() - before);

    let mut opened = 0;
    let mut round = 0;
    while round < 4000 {
        match File::open(path) {
            Result::Ok(_file) => opened = opened + 1,
            Result::Err(_) => {}
        }
        round = round + 1;
    }
    println!("opened {}", opened);

    let _ = fs::remove_dir_all(BASE);
}
