// kind = "pass"
// stdout = "first 6 6\nat 6\nback 0\nall 17 17\ntext 17 17\neof true\n97\n"
// exit = 0
// notes = "`BufReader<File>`: `read_until` past a seven-byte buffer, `stream_position` and `seek` accounting for the unread bytes, `read_to_string`, and `read_exact`'s `UnexpectedEof`."
// ---
//
// The seek arithmetic is the part a buffered reader cannot get wrong: after one
// `read_until` the buffer holds five unread bytes, so `stream_position` must answer
// the stream's offset and not the source's, and `seek(Start(0))` must put the stream
// back at its first byte. `read_to_string` reads the whole file through the provided
// body, and `read_exact` over a buffer longer than the stream is `UnexpectedEof`.
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};

const PATH: &str = "conformance-io-bufreader";

fn main() {
    let mut out = File::create(PATH).unwrap();
    out.write_all(b"alpha\nbeta\ngamma\n").unwrap();
    out.flush().unwrap();

    let mut r = BufReader::with_capacity(7, File::open(PATH).unwrap());
    let mut line: Vec<u8> = Vec::new();
    let n = r.read_until(b'\n', &mut line).unwrap();
    println!("first {} {}", n, line.len());
    let at = r.stream_position().unwrap();
    println!("at {}", at);
    let back = r.seek(SeekFrom::Start(0)).unwrap();
    println!("back {}", back);
    r.rewind().unwrap();
    let mut all: Vec<u8> = Vec::new();
    let total = r.read_to_end(&mut all).unwrap();
    println!("all {} {}", total, all.len());

    let mut text = String::new();
    let mut r2 = BufReader::new(File::open(PATH).unwrap());
    let tn = r2.read_to_string(&mut text).unwrap();
    println!("text {} {}", tn, text.len());

    let mut r3 = BufReader::new(File::open(PATH).unwrap());
    let mut six = [0u8; 6];
    r3.read_exact(&mut six).unwrap();
    let mut too_many = [0u8; 64];
    let mut r4 = BufReader::new(File::open(PATH).unwrap());
    match r4.read_exact(&mut too_many) {
        Ok(_) => println!("unexpected"),
        Err(error) => println!("eof {}", error.kind() == ErrorKind::UnexpectedEof),
    }
    println!("{}", six[0]);
    let _ = std::fs::remove_file(PATH);
}
