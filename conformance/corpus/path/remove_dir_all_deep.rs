// kind = "pass"
// stdout = "made 1200 levels\ndirectories 1200\nremoved ok\nabsent false\n"
// exit = 0
// notes = "`fs::remove_dir_all` on a 1,200-level tree, past the default descriptor limit: one directory's walk is given back before the next level's begins, and no level costs a stack frame."
// ---
//
// Two limits meet on a deep tree, and a recursive `remove_dir_all` hits both: a
// walk that is still open while its children are removed holds one descriptor per
// level of depth, so 1,200 levels pass Linux's default `ulimit -n` of 1,024 and
// fail with `EMFILE` even with no leak anywhere; and one call per level holds one
// stack frame per level, which a 300-level tree already exhausts on an 8 MB
// stack. The tree is therefore read first — one directory at a time, each walk
// given back before the next opens — and removed after, files first and then the
// directories children-before-parent.
//
// Each level holds a file beside its child directory, so the leaf removal is
// `unlink` as well as the `rmdir` of every level on the way out.
use std::fs;
use std::path::Path;
use std::result::Result;

const BASE: &str = "readdir-deep";
const LEVELS: i64 = 1200;

fn main() {
    let _ = fs::remove_dir_all(BASE);

    let mut made = 0;
    let mut path = BASE.to_string();
    while made < LEVELS {
        match fs::create_dir(&path) {
            Result::Ok(_) => {}
            Result::Err(err) => {
                println!("create failed at {}: {}", made, err);
                return;
            }
        }
        let item = Path::new(path.as_str()).join("f.txt");
        match fs::write(&item, "x".as_bytes()) {
            Result::Ok(_) => {}
            Result::Err(err) => {
                println!("write failed at {}: {}", made, err);
                return;
            }
        }
        path = Path::new(path.as_str()).join("d").to_str().unwrap().to_string();
        made = made + 1;
    }
    println!("made {} levels", made);

    // The count the walk has to agree on: the root and every level below it.
    let mut directories = 0;
    let mut at = BASE.to_string();
    let mut level = 0;
    while level < LEVELS {
        directories = directories + 1;
        at = Path::new(at.as_str()).join("d").to_str().unwrap().to_string();
        level = level + 1;
    }
    if Path::new(at.as_str()).exists() {
        directories = directories + 1;
    }
    println!("directories {}", directories);

    match fs::remove_dir_all(BASE) {
        Result::Ok(_) => println!("removed ok"),
        Result::Err(err) => println!("removed {}", err),
    }
    println!("absent {}", Path::new(BASE).exists());
}
