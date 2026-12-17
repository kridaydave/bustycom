// kind = "pass"
// stdout = "2 ok\n"
// exit = 0
//
// The receiver serde_json's `IoRead::new` writes: `reader.bytes()` where
// `reader: R` is a type parameter bounded by `io::Read`. The adaptor's type is
// the parameter's own, and the walk is the `Iterator` impl the spliced io module
// declares at that same bound.
// ---
use std::io::{Bytes, Read};

struct Source {
    data: Vec<u8>,
    at: usize,
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.data.len() {
            return Ok(0);
        }
        buf[0] = self.data[self.at];
        self.at += 1;
        Ok(1)
    }
}

fn adapt<R: Read>(reader: R) -> Bytes<R> {
    reader.bytes()
}

fn main() {
    let source = Source { data: vec![b'o', b'k'], at: 0 };
    let mut total = 0;
    let mut text = String::new();
    for step in adapt(source) {
        match step {
            Ok(byte) => {
                total += 1;
                text.push(byte as char);
            }
            Err(_) => break,
        }
    }
    println!("{} {}", total, text);
}
