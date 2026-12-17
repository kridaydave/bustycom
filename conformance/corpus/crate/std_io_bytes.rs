// kind = "pass"
// stdout = "3 z\n"
// exit = 0
//
// `std::io::Bytes`: the adaptor `Read::bytes` hands back, which rustc writes as
// a provided trait method and this build writes as the modelled io module's
// constructor. One byte a turn, and `Ok(0)` from `read` is the end of the
// stream rather than an error.
// ---
use std::io::{Bytes, Read};

struct Tap {
    left: usize,
}

impl Read for Tap {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.left {
            0 => Ok(0),
            _ => {
                self.left -= 1;
                buf[0] = b'z';
                Ok(1)
            }
        }
    }
}

fn main() {
    let mut bytes: Bytes<Tap> = Tap { left: 3 }.bytes();
    let mut n = 0;
    let mut last = 0u8;
    loop {
        match bytes.next() {
            Some(Ok(byte)) => {
                n += 1;
                last = byte;
            }
            Some(Err(_)) => break,
            None => break,
        }
    }
    println!("{} {}", n, last as char);
}
