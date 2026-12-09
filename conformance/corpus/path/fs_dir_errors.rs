// kind = "pass"
// stdout = "create: ok\ncreate again: exists true raw 17\ncreate child: ok\nwrite: ok\nremove_dir full: not_empty true raw 39\nchild there true\nremove tree: ok\ngone false\nremove missing: No such file or directory (os error 2) raw 2\nremove_dir missing: not_found true raw 2\nremake: ok\nremove_dir: ok\nabsent false\n"
// exit = 0
// notes = "`create_dir` and `remove_dir` refusing what they refuse, `remove_dir_all` emptying a tree, and the errno and kind behind each failure."
// ---
//
// The directory half of `std::fs` and the `io::Error` each call answers with: the
// `errno` behind it, the `ErrorKind` that `errno` maps to, and the text `{}`
// prints for it. Every line is a fact the kernel and its `strerror` text own, so
// both compilers have to print the same bytes; the directory is a fixed path the
// program clears first, which keeps the comparison stable.
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::result::Result;

const BASE: &str = "conformance-fs-dirs";

fn raw(error: &std::io::Error) -> i64 {
    match error.raw_os_error() {
        Some(code) => code as i64,
        None => -1,
    }
}

fn main() {
    let _ = fs::remove_dir_all(BASE);

    match fs::create_dir(BASE) {
        Result::Ok(_) => println!("create: ok"),
        Result::Err(_) => println!("create: failed"),
    }
    // `create_dir` is the one that refuses an existing directory: it is
    // `create_dir_all` that treats it as success.
    match fs::create_dir(BASE) {
        Result::Ok(_) => println!("create again: ok"),
        Result::Err(err) => println!(
            "create again: exists {} raw {}",
            err.kind() == ErrorKind::AlreadyExists,
            raw(&err)
        ),
    }

    let child = Path::new(BASE).join("child");
    match fs::create_dir(&child) {
        Result::Ok(_) => println!("create child: ok"),
        Result::Err(_) => println!("create child: failed"),
    }
    let item = child.join("item.txt");
    match fs::write(&item, "x".as_bytes()) {
        Result::Ok(_) => println!("write: ok"),
        Result::Err(_) => println!("write: failed"),
    }
    // A directory that still holds an entry: `rmdir` says `ENOTEMPTY`, which is
    // the kind rustc names `DirectoryNotEmpty`.
    match fs::remove_dir(&child) {
        Result::Ok(_) => println!("remove_dir full: ok"),
        Result::Err(err) => println!(
            "remove_dir full: not_empty {} raw {}",
            err.kind() == ErrorKind::DirectoryNotEmpty,
            raw(&err)
        ),
    }
    println!("child there {}", child.exists());

    match fs::remove_dir_all(BASE) {
        Result::Ok(_) => println!("remove tree: ok"),
        Result::Err(err) => println!("remove tree: {}", err),
    }
    println!("gone {}", Path::new(BASE).exists());

    // A path that is not there, rendered the way rustc renders it: the C
    // library's `strerror` text for the `errno`, then the number.
    match fs::remove_dir_all(BASE) {
        Result::Ok(_) => println!("remove missing: ok"),
        Result::Err(err) => println!("remove missing: {} raw {}", err, raw(&err)),
    }
    match fs::remove_dir(BASE) {
        Result::Ok(_) => println!("remove_dir missing: ok"),
        Result::Err(err) => println!(
            "remove_dir missing: not_found {} raw {}",
            err.kind() == ErrorKind::NotFound,
            raw(&err)
        ),
    }

    // An empty directory removed by the single-directory call: the success path
    // of `remove_dir`, and of `create_dir` after a `remove_dir_all` took the tree.
    match fs::create_dir(BASE) {
        Result::Ok(_) => println!("remake: ok"),
        Result::Err(_) => println!("remake: failed"),
    }
    match fs::remove_dir(BASE) {
        Result::Ok(_) => println!("remove_dir: ok"),
        Result::Err(_) => println!("remove_dir: failed"),
    }
    println!("absent {}", Path::new(BASE).exists());
}
