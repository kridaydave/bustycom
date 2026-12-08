//! The file surface: a directory made, two files written, read back, stat'd,
//! listed, seeked and removed.
//!
//! Everything it prints is a fact about the kernel, so both compilers have to
//! print the same bytes. The directory is a fixed path that each run clears first,
//! which is what keeps the comparison stable while still letting two runs of the
//! same program touch a real filesystem.

use std::fs::create_dir_all;
use std::fs::metadata;
use std::fs::read_dir;
use std::fs::remove_file;
use std::fs::write;
use std::fs::File;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::result::Result;
use std::str::from_utf8;

fn describe(path: &str) {
    match metadata(path) {
        Result::Ok(found) => {
            println!("metadata {}: file {} dir {}", path, found.is_file(), found.is_dir());
        }
        // A path that is not there is the one error this program meets, so its
        // kind is what proves `io::Error::kind` reads what the kernel said.
        Result::Err(problem) => match problem.kind() {
            ErrorKind::NotFound => println!("metadata {}: missing", path),
            ErrorKind::PermissionDenied => println!("metadata {}: denied", path),
            _ => println!("metadata {}: other", path),
        },
    }
}

// A file's length, which is the one number `metadata` reports that the kernel
// owns rather than the filesystem's own bookkeeping: a directory's `len` is the
// blocks its entries fit in, and comparing that between two runs compares the
// filesystem, not the compiler.
fn size(path: &str) {
    match metadata(path) {
        Result::Ok(found) => println!("size {}: {}", path, found.len()),
        Result::Err(_) => println!("size {}: missing", path),
    }
}

fn contents(path: &str) {
    let mut file = match File::open(path) {
        Result::Ok(handle) => handle,
        Result::Err(_) => {
            println!("open {}: failed", path);
            return;
        }
    };
    let mut buffer = [0u8; 64];
    match file.read(&mut buffer) {
        Result::Ok(read) => match from_utf8(&buffer[..read]) {
            Result::Ok(text) => println!("contents {}: [{}]", path, text),
            Result::Err(problem) => println!("contents {}: not utf8, valid up to {}", path, problem.valid_up_to()),
        },
        Result::Err(_) => println!("read {}: failed", path),
    }
}

fn tail(path: &str) {
    let mut file = match File::open(path) {
        Result::Ok(handle) => handle,
        Result::Err(_) => {
            println!("open {}: failed", path);
            return;
        }
    };
    match file.seek(SeekFrom::Start(3u64)) {
        Result::Ok(at) => println!("seek {}: at {}", path, at),
        Result::Err(_) => println!("seek {}: failed", path),
    }
    let mut rest = [0u8; 64];
    match file.read(&mut rest) {
        Result::Ok(read) => match from_utf8(&rest[..read]) {
            Result::Ok(text) => println!("tail {}: [{}]", path, text),
            Result::Err(_) => println!("tail {}: not utf8", path),
        },
        Result::Err(_) => println!("tail {}: failed", path),
    }
    match file.seek(SeekFrom::End(-1i64)) {
        Result::Ok(at) => println!("end {}: at {}", path, at),
        Result::Err(_) => println!("end {}: failed", path),
    }
}

fn list(dir: &str) {
    match read_dir(dir) {
        Result::Ok(entries) => {
            let mut count = 0usize;
            for entry in entries {
                match entry {
                    Result::Ok(_) => count = count + 1,
                    Result::Err(_) => println!("entry: failed"),
                }
            }
            println!("entries {}: {}", dir, count);
        }
        Result::Err(_) => println!("read_dir {}: failed", dir),
    }
}

fn main() {
    let alpha = "/tmp/busty-io-fs-corpus/alpha.txt";
    let beta = "/tmp/busty-io-fs-corpus/beta.txt";
    let dir = "/tmp/busty-io-fs-corpus";

    // A run that follows another one starts from the same state: the files it is
    // about to write are gone before it writes them.
    remove_file(alpha);
    remove_file(beta);
    describe(alpha);

    match create_dir_all(dir) {
        Result::Ok(_) => println!("create_dir_all {}: made", dir),
        Result::Err(_) => println!("create_dir_all {}: failed", dir),
    }

    {
        let mut handle = match File::create(alpha) {
            Result::Ok(file) => file,
            Result::Err(_) => {
                println!("create {}: failed", alpha);
                return;
            }
        };
        let greeting = [104u8, 101u8, 108u8, 108u8, 111u8, 10u8];
        match handle.write(&greeting) {
            Result::Ok(written) => println!("write {}: {}", alpha, written),
            Result::Err(_) => println!("write {}: failed", alpha),
        }
    }

    let second = [97u8, 98u8, 10u8];
    match write(beta, &second) {
        Result::Ok(_) => println!("fs::write {}: written", beta),
        Result::Err(_) => println!("fs::write {}: failed", beta),
    }

    describe(alpha);
    describe(beta);
    describe(dir);
    size(alpha);
    size(beta);
    contents(alpha);
    contents(beta);
    tail(alpha);
    list(dir);

    match remove_file(beta) {
        Result::Ok(_) => println!("remove {}: removed", beta),
        Result::Err(_) => println!("remove {}: failed", beta),
    }
    describe(beta);
    list(dir);
}
