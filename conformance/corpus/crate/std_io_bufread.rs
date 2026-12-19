// kind = "pass"
// stdout = "4 3 1 1 99 0\n"
// exit = 0
//
// `std::io::BufRead` and `BufReader`: the buffered reader hands out the bytes it
// holds, `consume` moves the cursor over them without reading, and a `read` whose
// buffer is smaller than the one held copies out of it rather than reaching past
// it. rustc's `fill_buf`/`consume` are required methods of a trait whose other
// members it provides; this build declares the two and no others.
// ---
use std::io::{BufRead, BufReader, Read};

struct Tap {
    left: usize,
    next: u8,
}

impl Read for Tap {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.left {
            0 => Ok(0),
            _ => {
                let n = match self.left > 3 {
                    true => 3,
                    false => self.left,
                };
                let mut i = 0;
                while i < n {
                    buf[i] = self.next + i as u8;
                    i += 1;
                }
                self.next += n as u8;
                self.left -= n;
                Ok(n)
            }
        }
    }
}

fn main() {
    let mut reader = BufReader::with_capacity(4, Tap { left: 7, next: b'a' });
    let first = match reader.fill_buf() {
        Ok(bytes) => bytes.len(),
        Err(_) => 0,
    };
    reader.consume(2);
    let second = match reader.fill_buf() {
        Ok(bytes) => bytes.len(),
        Err(_) => 0,
    };
    let mut small = [0u8; 1];
    let read = match reader.read(&mut small) {
        Ok(n) => n,
        Err(_) => 0,
    };
    println!("{} {} {} {} {} {}", reader.capacity(), first, second, read, small[0], reader.buffer().len());
}
