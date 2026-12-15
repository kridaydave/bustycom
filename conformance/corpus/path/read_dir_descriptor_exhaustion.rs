// kind = "pass"
// stdout = "never walked 1200\nwalked 1200 entries 3600\npartial 2\nearly 1\nnested 9\nstill there true\n"
// exit = 0
// notes = "A walk is one descriptor: 1200 directories read past the default descriptor limit, however the walk ends — never started, exhausted, broken out of, returned from early, or nested inside another walk."
// ---
//
// `ReadDir` holds a `DIR *`, so the count of directories one process can have
// read at once is the process's descriptor limit. Every shape below runs more
// than 1,024 times — Linux's default `ulimit -n` — so a walk that does not give
// its descriptor back fails with `EMFILE` long before the last round, and the
// failing round's number is what the program prints. The rounds are
// counter-driven rather than time-driven so both compilers print the same six
// lines.
//
// The four ways a walk ends are four different drop points: a value that is
// never walked (`never walked`), an exhausted walk (`walked`), a `break` out of
// the body after two entries (`partial`), and a `?`/`return` from inside the
// body (`early`). `nested` walks a directory while the walk over that same
// directory is still open, which is the one shape that legitimately holds two
// descriptors at once.
use std::fs;
use std::path::Path;
use std::result::Result;

const BASE: &str = "readdir-exhaustion";
const ROUNDS: i64 = 1200;

fn write_entry(name: &str) {
    let path = Path::new(BASE).join(name);
    match fs::write(&path, "x".as_bytes()) {
        Result::Ok(_) => {}
        Result::Err(err) => println!("write {} failed: {}", name, err),
    }
}

fn walked(path: &str) -> i64 {
    let mut n = 0;
    match fs::read_dir(path) {
        Result::Ok(entries) => {
            for entry in entries {
                match entry {
                    Result::Ok(_) => n = n + 1,
                    Result::Err(_) => {}
                }
            }
        }
        Result::Err(_) => {}
    }
    n
}

fn partial(path: &str) -> i64 {
    let mut n = 0;
    match fs::read_dir(path) {
        Result::Ok(entries) => {
            for entry in entries {
                match entry {
                    Result::Ok(_) => {
                        n = n + 1;
                        if n == 2 {
                            break;
                        }
                    }
                    Result::Err(_) => {}
                }
            }
        }
        Result::Err(_) => {}
    }
    n
}

fn early(path: &str) -> Result<i64, std::io::Error> {
    let entries = fs::read_dir(path)?;
    for entry in entries {
        let entry = entry?;
        return Result::Ok(entry.file_name().len() as i64);
    }
    Result::Ok(0)
}

fn nested(path: &str) -> i64 {
    let mut n = 0;
    match fs::read_dir(path) {
        Result::Ok(outer) => {
            for o in outer {
                match o {
                    Result::Ok(_) => match fs::read_dir(path) {
                        Result::Ok(inner) => {
                            for i in inner {
                                match i {
                                    Result::Ok(_) => n = n + 1,
                                    Result::Err(_) => {}
                                }
                            }
                        }
                        Result::Err(_) => {}
                    },
                    Result::Err(_) => {}
                }
            }
        }
        Result::Err(_) => {}
    }
    n
}

fn main() {
    let _ = fs::remove_dir_all(BASE);
    match fs::create_dir(BASE) {
        Result::Ok(_) => {}
        Result::Err(err) => {
            println!("create failed: {}", err);
            return;
        }
    }
    write_entry("a");
    write_entry("b");
    write_entry("c");

    // A value nobody walks: the descriptor has to go back at the end of the
    // statement that opened it, or this loop stops at the limit.
    let mut opened = 0;
    let mut i = 0;
    while i < ROUNDS {
        match fs::read_dir(BASE) {
            Result::Ok(_) => opened = opened + 1,
            Result::Err(_) => {}
        }
        i = i + 1;
    }
    println!("never walked {}", opened);

    let mut walks = 0;
    let mut entries = 0;
    i = 0;
    while i < ROUNDS {
        let count = walked(BASE);
        if count == 3 {
            walks = walks + 1;
            entries = entries + count;
        }
        i = i + 1;
    }
    println!("walked {} entries {}", walks, entries);

    let stopped = partial(BASE);
    println!("partial {}", stopped);

    let first = match early(BASE) {
        Result::Ok(n) => n,
        Result::Err(_) => -1,
    };
    println!("early {}", first);

    println!("nested {}", nested(BASE));

    println!("still there {}", Path::new(BASE).exists());
}
