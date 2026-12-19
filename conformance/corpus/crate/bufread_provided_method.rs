// kind = "refuse"
// stdout = "5\n"
// exit = 0
// code = "BUSTY002"
//
// `BufRead::read_line` is one of the four methods rustc *provides* on top of
// `fill_buf` and `consume`; this build writes no provided method body, so the two
// required methods are the whole surface. rustc builds and runs this and prints
// the line's length. The call used to answer `E0599 no method named read_line`,
// which says the method does not exist — the one thing that is not true.
// ---
use std::io::{BufRead, BufReader};
use std::io::Read;

struct Once {
    left: usize,
}

impl Read for Once {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.left {
            0 => Ok(0),
            _ => {
                buf[0] = b'x';
                self.left -= 1;
                Ok(1)
            }
        }
    }
}

fn first_line<T: BufRead>(reader: &mut T) -> usize {
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(n) => n,
        Err(_) => 0,
    }
}

fn main() {
    let mut reader = BufReader::with_capacity(4, Once { left: 5 });
    println!("{}", first_line(&mut reader));
}
