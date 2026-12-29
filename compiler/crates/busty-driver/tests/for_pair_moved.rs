//! A `for (key, value)` head binds fresh locals each turn, so moving both into
//! collections inside the body is not a use-after-move across the loop's back edge.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_pair_for_loop_may_move_both_bindings_each_turn() {
    let dir = std::env::temp_dir().join(format!("bustc-for-pair-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
#[derive(Clone)]
struct Id(u32);
struct FM<K, V> { keys: Vec<K>, values: Vec<V> }
impl<K, V> FM<K, V> {
    fn new() -> Self { FM { keys: Vec::new(), values: Vec::new() } }
    fn extend_unchecked(&mut self, iter: impl IntoIterator<Item = (K, V)>) {
        for (key, value) in iter {
            self.keys.push(key);
            self.values.push(value);
        }
    }
}
fn main() {
    let data: Vec<(Id, Vec<Id>)> = vec![(Id(1), vec![Id(2)])];
    let mut fm: FM<Id, Vec<Id>> = FM::new();
    fm.extend_unchecked(data.into_iter());
    println!("{}", fm.keys.len());
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the pair loop compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");
}
