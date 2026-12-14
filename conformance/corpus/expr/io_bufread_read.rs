// kind = "pass"
// stdout = "runs 4 bytes 13\nline 6 of 6\nrest 4 first 98\nexact 48 49 50\nvec 3\n"
// exit = 0
// notes = "`BufRead`'s required pair and the `Read` provided methods: buffer runs, `read_until`, `read_to_end`, `read_exact`, and a `Vec<u8>` writer."
// ---
//
// The reader half of the io surface over a byte slice, which is a `Read` this build
// implements the way rustc does: `fill_buf`/`consume` hand the buffer out a run at a
// time (a four-byte buffer over a thirteen-byte stream is four runs), `read_until`
// stops after the delimiter, `read_to_end` takes the rest, and `read_exact` fills a
// short buffer from the front of the stream.
use std::io::{BufRead, BufReader, Read, Write};

fn main() {
    let text: &[u8] = b"one\ntwo\nthree";
    let mut r = BufReader::with_capacity(4, text);
    let mut runs = 0;
    let mut total = 0;
    loop {
        let n = match r.fill_buf() {
            Ok(seen) => seen.len(),
            Err(_) => 0,
        };
        if n == 0 {
            break;
        }
        runs += 1;
        total += n;
        r.consume(n);
    }
    println!("runs {} bytes {}", runs, total);

    let text2: &[u8] = b"alpha\nbeta";
    let mut r2 = BufReader::new(text2);
    let mut line: Vec<u8> = Vec::new();
    let n = r2.read_until(b'\n', &mut line).unwrap();
    println!("line {} of {}", n, line.len());
    let mut rest: Vec<u8> = Vec::new();
    let m = r2.read_to_end(&mut rest).unwrap();
    println!("rest {} first {}", m, rest[0]);

    let text3: &[u8] = b"0123456789";
    let mut r3 = BufReader::with_capacity(8, text3);
    let mut out = [0u8; 3];
    r3.read_exact(&mut out).unwrap();
    println!("exact {} {} {}", out[0], out[1], out[2]);

    let mut w: Vec<u8> = Vec::new();
    w.write_all(b"cap").unwrap();
    println!("vec {}", w.len());
}
