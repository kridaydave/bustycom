// kind = "pass"
// stdout = "count=1\nnamed=true\nabsolute=true\ncwd_ok=true\ncwd_is_dir=true\ncwd_named=true\n"
// exit = 0
// notes = "`env::args` as a list of owned strings, and `env::current_dir` as an owned path: the argument table and the working directory both reach a crate."
// ---
//
// The two things a program asks the process about itself. `args` is one word —
// the binary's own path, since the harness runs it with no arguments — and the
// path is named by this crate, so both compilers print the same booleans while
// the directories they run from differ per run.
//
// `current_dir` is the same shape one level out: `getcwd`'s bytes, owned by the
// `PathBuf` the call answers rather than borrowed from a buffer that dies with
// the frame. `is_dir` and `file_name` are read through rustc's own `Path` surface,
// so a path that only looked like a string would fail here.
use std::env;

fn main() {
    let mut count = 0;
    let mut first = String::new();
    for arg in env::args() {
        if count == 0 {
            first = arg;
        }
        count = count + 1;
    }
    println!("count={}", count);
    println!("named={}", first.ends_with("process_env_args_cwd"));
    println!("absolute={}", first.starts_with('/'));
    match env::current_dir() {
        Ok(dir) => {
            println!("cwd_ok=true");
            println!("cwd_is_dir={}", dir.is_dir());
            println!("cwd_named={}", dir.file_name().is_some());
        }
        Err(_) => {
            println!("cwd_ok=false");
            println!("cwd_is_dir=false");
            println!("cwd_named=false");
        }
    }
}
