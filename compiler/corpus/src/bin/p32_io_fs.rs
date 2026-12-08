//! The file surface: a directory made, files written, read back, stat'd, seeked,
//! listed and removed.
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
fn size(path: &str) -> Result<u64, std::io::Error> {
    let found = metadata(path)?;
    Result::Ok(found.len())
}

// `?` is what a program uses instead of matching every `Result`, so the corpus
// runs it: a create, a write, a read and a stat, each stopping at its first error.
fn seed(path: &str) -> Result<usize, std::io::Error> {
    let mut handle = File::create(path)?;
    let greeting = [104u8, 101u8, 108u8, 108u8, 111u8, 10u8];
    let written = handle.write(&greeting)?;
    Result::Ok(written)
}

fn read_back(path: &str) -> Result<usize, std::io::Error> {
    let mut file = File::open(path)?;
    let mut buffer = [0u8; 64];
    let taken = file.read(&mut buffer)?;
    match from_utf8(&buffer[..taken]) {
        Result::Ok(text) => println!("contents {}: [{}]", path, text),
        Result::Err(problem) => println!("contents {}: not utf8, valid up to {}", path, problem.valid_up_to()),
    }
    Result::Ok(taken)
}

fn tails(path: &str) {
    let mut file = match File::open(path) {
        Result::Ok(handle) => handle,
        Result::Err(_) => {
            println!("open {}: failed", path);
            return;
        }
    };
    match file.seek(SeekFrom::Start(3u64)) {
        Result::Ok(at) => println!("seek start {}: at {}", path, at),
        Result::Err(_) => println!("seek start {}: failed", path),
    }
    match file.seek(SeekFrom::Current(1i64)) {
        Result::Ok(at) => println!("seek current {}: at {}", path, at),
        Result::Err(_) => println!("seek current {}: failed", path),
    }
    let mut rest = [0u8; 64];
    match file.read(&mut rest) {
        Result::Ok(taken) => match from_utf8(&rest[..taken]) {
            Result::Ok(text) => println!("tail {}: [{}]", path, text),
            Result::Err(_) => println!("tail {}: not utf8", path),
        },
        Result::Err(_) => println!("tail {}: failed", path),
    }
    match file.seek(SeekFrom::End(-1i64)) {
        Result::Ok(at) => println!("seek end {}: at {}", path, at),
        Result::Err(_) => println!("seek end {}: failed", path),
    }
}

// A directory is a `for` loop over `read_dir`, and each turn is a `Result`. The
// entry's *name* is not printed here: rustc's `DirEntry::file_name` is an
// `OsString`, which has no `Display`, so a name this build returns as a `&str`
// cannot be printed by a program rustc also builds. `compiler/corpus/README.md`
// names that divergence; the count is what both compilers can compare.
fn list(dir: &str) {
    match read_dir(dir) {
        Result::Ok(entries) => {
            let mut count = 0usize;
            for entry in entries {
                match entry {
                    Result::Ok(_) => count = count + 1,
                    Result::Err(_) => println!("entry {}: failed", dir),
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
    let gamma = "/tmp/busty-io-fs-corpus/gamma.txt";
    let dir = "/tmp/busty-io-fs-corpus";

    // A run that follows another one starts from the same state: the files it is
    // about to write are gone before it writes them.
    remove_file(alpha);
    remove_file(beta);
    remove_file(gamma);
    describe(alpha);

    match create_dir_all(dir) {
        Result::Ok(_) => println!("create_dir_all {}: made", dir),
        Result::Err(_) => println!("create_dir_all {}: failed", dir),
    }

    match seed(alpha) {
        Result::Ok(written) => println!("seed {}: {}", alpha, written),
        Result::Err(_) => println!("seed {}: failed", alpha),
    }

    let second = [97u8, 98u8, 10u8];
    match write(beta, &second) {
        Result::Ok(_) => println!("fs::write {}: written", beta),
        Result::Err(_) => println!("fs::write {}: failed", beta),
    }

    describe(alpha);
    describe(beta);
    describe(dir);
    match size(alpha) {
        Result::Ok(bytes) => println!("size {}: {}", alpha, bytes),
        Result::Err(_) => println!("size {}: failed", alpha),
    }
    match size(beta) {
        Result::Ok(bytes) => println!("size {}: {}", beta, bytes),
        Result::Err(_) => println!("size {}: failed", beta),
    }

    match read_back(alpha) {
        Result::Ok(taken) => println!("read {}: {}", alpha, taken),
        Result::Err(_) => println!("read {}: failed", alpha),
    }
    match read_back(beta) {
        Result::Ok(taken) => println!("read {}: {}", beta, taken),
        Result::Err(_) => println!("read {}: failed", beta),
    }
    tails(alpha);

    // A byte string that is not UTF-8: `from_utf8` says where the well-formed part
    // ends, and a file that carries one is a file like any other.
    let broken = [65u8, 226u8];
    match write(gamma, &broken) {
        Result::Ok(_) => println!("fs::write {}: written", gamma),
        Result::Err(_) => println!("fs::write {}: failed", gamma),
    }
    match read_back(gamma) {
        Result::Ok(taken) => println!("read {}: {}", gamma, taken),
        Result::Err(_) => println!("read {}: failed", gamma),
    }

    list(dir);

    match remove_file(beta) {
        Result::Ok(_) => println!("remove {}: removed", beta),
        Result::Err(_) => println!("remove {}: failed", beta),
    }
    describe(beta);
    list(dir);
}
