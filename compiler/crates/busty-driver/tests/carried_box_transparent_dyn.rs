//! A carried generic body that boxes a concrete iterator inside a transparent
//! wrapper and unsizes it to a trait object releases the box at its return,
//! and builds the table over the wrapper's inner type.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-carried-box-transparent-dyn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(
        &file,
        r#"
mod drops {
    use core::mem::ManuallyDrop;
    use core::ops::{Deref, DerefMut};
    #[repr(transparent)]
    pub struct NoDrop<T: ?Sized>(ManuallyDrop<T>);
    impl<T> NoDrop<T> {
        pub fn new(value: T) -> Self { NoDrop(ManuallyDrop::new(value)) }
    }
    impl<T: ?Sized> Deref for NoDrop<T> {
        type Target = T;
        fn deref(&self) -> &T { &self.0 }
    }
    impl<T: ?Sized> DerefMut for NoDrop<T> {
        fn deref_mut(&mut self) -> &mut T { &mut self.0 }
    }
}

pub trait IterTrait<T>: Iterator<Item = T> + DoubleEndedIterator + ExactSizeIterator {}

pub struct Iter<T> {
    inner: Box<drops::NoDrop<dyn IterTrait<T>>>,
}

struct PrivateIter<T> {
    inner: std::vec::IntoIter<T>,
}

impl<T> Iterator for PrivateIter<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> { self.inner.next() }
    fn size_hint(&self) -> (usize, Option<usize>) { self.inner.size_hint() }
}
impl<T> DoubleEndedIterator for PrivateIter<T> {
    fn next_back(&mut self) -> Option<T> { self.inner.next_back() }
}
impl<T> ExactSizeIterator for PrivateIter<T> {
    fn len(&self) -> usize { self.inner.len() }
}
impl<T: Clone> Clone for PrivateIter<T> {
    fn clone(&self) -> Self { PrivateIter { inner: self.inner.clone() } }
}
impl<T> IterTrait<T> for PrivateIter<T> {}

pub struct Holder<T> {
    pub items: Vec<T>,
}

impl<T: Clone> Holder<T> {
    pub fn iter(&self) -> Iter<T> {
        Iter {
            inner: Box::new(drops::NoDrop::new(PrivateIter { inner: self.items.clone().into_iter() })),
        }
    }
}
"#,
    )
    .expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_boxed_transparent_iterator_crosses_as_a_trait_object() {
    let dir = scratch();
    let (built, stderr) = build_dep(&bustc(), &dir);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let h = dep::Holder { items: vec![1u8, 2] };
    let it = h.iter();
    let _ = it;
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--emit=metadata", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe.bmeta"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the boxed iterator crosses; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
