#[macro_export]
macro_rules! own {
    () => {
        1
    };
}

// Reachable by path in rustc (`mid::m!`), and no record at all in the image this
// build writes: a macro re-exported out of another crate is the one name the
// `#[macro_export]` set cannot account for.
pub use inner::m;
