//! `Vec::clone(&self.inner)` on an `Rc<Vec<T>>` deref-coerces the argument to
//! the vector. It must clone through the reference and the smart pointer rather
//! than resolving `Rc::clone` and returning `Rc<Vec<T>>`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn vec_clone_through_rc_reaches_the_vector() {
    let dir = std::env::temp_dir().join(format!("bustc-vec-clone-rc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::rc::Rc;

#[derive(Clone)]
enum TokenTree {
    Leaf(u8),
    Other,
}

struct RcVec<T> {
    inner: Rc<Vec<T>>,
}

struct RcVecBuilder<T> {
    inner: Vec<T>,
}

impl<T> RcVec<T> {
    fn make_owned(mut self) -> RcVecBuilder<T>
    where
        T: Clone,
    {
        let vec = if let Some(owned) = Rc::get_mut(&mut self.inner) {
            std::mem::take(owned)
        } else {
            Vec::clone(&self.inner)
        };
        RcVecBuilder { inner: vec }
    }
}

fn main() {
    let r = RcVec { inner: Rc::new(vec![TokenTree::Leaf(1), TokenTree::Other]) };
    println!("{}", r.make_owned().inner.len());
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the Vec::clone deref coercion compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
}
