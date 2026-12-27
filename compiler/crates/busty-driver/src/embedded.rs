//! The embedded Rust source this compiler splices into a crate.
//!
//! Each literal lives in `src/embedded/<NAME>.rs.txt` as the Rust text a
//! maintainer reads, comments and all. `build.rs` drops the comment lines — the
//! copy a compile splices leaves them behind anyway — and emits one `&'static str`
//! per file pointing at the stripped text, so the compiler's own image does not
//! carry prose no compile parses.

include!(concat!(env!("OUT_DIR"), "/embedded_text.rs"));
