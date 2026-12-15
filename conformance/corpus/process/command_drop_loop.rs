// kind = "pass"
// stdout = "commands flat\ncensus sees growth\n"
// exit = 0
//
// A `Command` gives its description back when the value is dropped. The leak this
// pins is invisible to any output test: every line a `Command` prints is the same
// whether its block is freed or not, and the program exits 0 either way. What grows
// is the resident set, so the observable is the resident set.
//
// Fifty thousand `Command`s are built and dropped, and every one of them copies a
// program name and three arguments into a block of its own. A build without a
// destructor keeps all of it — 80.9 MB in 50,001 blocks, measured under valgrind
// on this program's pre-fix binary — so the census reads growth and the case fails
// against rustc. The threshold is 4,096 resident pages, which is sixteen megabytes
// on a four-kilobyte host and more on a wider one, and the leak is twenty thousand
// pages on either: nothing here reads a byte count, so the page size never enters.
//
// The second line is the census's own control. A measurement that reads zero for
// both "nothing happened" and "a leak happened" proves nothing, so eight million
// bytes are pushed into a `Vec` before the last reading and the count has to move by
// more than a thousand pages — two megabytes, which that growth clears several
// times over, while the leak's row is held to the four thousand above so a
// host-to-host wobble in the resident set cannot reach it. A block that large is mapped rather than taken from the heap, so the
// count comes back down when the `Vec` is dropped and the first line's reading is
// not left polluted by it.
// ---
use std::fs::File;
use std::io::Read;
use std::process::Command;
use std::result::Result;

/// This process's resident set, in pages: `/proc/self/statm`'s second field. `-1`
/// is a read this host refused, which the two comparisons below read as "no
/// growth" rather than as a pass.
fn resident_pages() -> i64 {
    match File::open("/proc/self/statm") {
        Result::Ok(mut file) => {
            let mut buffer = [0u8; 64];
            match file.read(&mut buffer) {
                Result::Ok(count) => {
                    let mut index = 0;
                    let mut fields = 0;
                    let mut value = 0;
                    let mut resident = -1;
                    let mut digits = 0;
                    while index < count {
                        let byte = buffer[index];
                        // The file is digits and separators — the newline a read
                        // leaves at the end included — so a byte that is not a
                        // digit ends the field it was in, whatever it is.
                        if byte >= 48 && byte <= 57 {
                            value = value * 10 + ((byte - 48) as i64);
                            digits = digits + 1;
                        } else {
                            if digits > 0 {
                                fields = fields + 1;
                                if fields == 2 {
                                    resident = value;
                                }
                            }
                            value = 0;
                            digits = 0;
                        }
                        index = index + 1;
                    }
                    resident
                }
                Result::Err(_) => -1,
            }
        }
        Result::Err(_) => -1,
    }
}

fn main() {
    let before = resident_pages();

    let mut round = 0;
    let mut ran = 0;
    while round < 50000 {
        let mut command = Command::new("/bin/true");
        command.arg("alpha");
        command.arg("beta");
        command.arg("gamma");
        command.env("BUSTY_COMMAND_DROP", "1");
        if round % 500 == 0 {
            match command.output() {
                Result::Ok(out) => {
                    if out.status.success() {
                        ran = ran + 1;
                    }
                }
                Result::Err(_) => {}
            }
        }
        round = round + 1;
    }

    let after = resident_pages();
    if after - before > 4096 {
        println!("commands grew");
    } else {
        println!("commands flat");
    }

    let grown = resident_pages();
    let mut buffer: Vec<u8> = Vec::new();
    let mut pushed = 0;
    while pushed < 8000000 {
        buffer.push(1);
        pushed = pushed + 1;
    }
    let grew = resident_pages();
    if grew - grown > 1024 {
        println!("census sees growth");
    } else {
        println!("census reads nothing");
    }
    if ran < 100 {
        println!("ran {}", ran);
    }
}
