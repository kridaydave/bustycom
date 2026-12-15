//! The `mod` file chain bound, pinned so the number cannot move silently.
//!
//! `MAX_MODULE_DEPTH` is a divergence from rustc — a 66-file chain is ordinary code
//! that rustc builds — so the divergence is named in
//! `compiler/corpus/README.md` and the number itself is a fact here: at the bound
//! the crate compiles, one file deeper it is refused under `BUSTY002`. A bound that
//! drifts without this test failing is a bound nobody chose.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A crate whose `main.rs` declares `mod m0;`, `m0.rs` declares `mod m1;`, … for
/// `files` files in total. The last file declares nothing.
fn chain(name: &str, files: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-module-depth-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), "mod m0;\n\nfn main() {\n    m0::leaf();\n}\n")
        .expect("the root file");
    // A module file looks in a directory named after its stem, so each level is one
    // directory deeper: `m0.rs` declares `mod m1;` and finds `m0/m1.rs`.
    let mut at = dir.clone();
    for level in 1..files {
        let last = level + 1 == files;
        let body = if last {
            // The innermost file prints, so the built crate is a program whose
            // output says the whole chain resolved, not just that it linked.
            "pub fn leaf() { println!(\"leaf\"); }\n".to_owned()
        } else {
            format!("mod m{level};\n\npub fn leaf() {{\n    m{level}::leaf();\n}}\n")
        };
        std::fs::write(at.join(format!("m{}.rs", level - 1)), body).expect("a file in the chain");
        at = at.join(format!("m{}", level - 1));
        std::fs::create_dir_all(&at).expect("a module directory");
    }
    dir
}

fn compile(source: &Path, out: &Path) -> (Option<i32>, String) {
    let output = Command::new(bustc())
        .args(["--crate-name", "chain", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(out)
        .arg(source)
        .output()
        .expect("bustc runs");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn a_path_attribute_on_a_mod_reads_the_named_file() {
    // `#[path]` moves the file a `mod` names, and the loader honours it: the
    // file the attribute names is read relative to the declaring file, not the
    // by-name search beside it — proc-macro2's `#[path = "wrapper.rs"] mod imp;`
    // is the shape. (Every *other* attribute on a `mod` is judged like any other
    // item's — see `a_mod_attribute_that_decides_nothing_is_accepted`.)
    //
    // Both files exist and both print, so the assertion is what the program says,
    // not that it linked: a loader that ignored the attribute would find `a.rs`
    // beside the root and still produce a binary that exits 0 — one that prints
    // the by-name file's line instead of the named one's.
    let dir = std::env::temp_dir().join(format!("bustc-mod-attr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), "#[path = \"z.rs\"]\nmod a;\n\nfn main() {\n    a::f();\n}\n").expect("the root file");
    std::fs::write(dir.join("z.rs"), "pub fn f() { println!(\"named file\"); }\n").expect("the file the attribute names");
    std::fs::write(dir.join("a.rs"), "pub fn f() { println!(\"by name\"); }\n").expect("the decoy beside the root");
    let out = std::env::temp_dir().join(format!("bustc-mod-attr-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");
    let (code, stderr) = compile(&dir.join("main.rs"), &out);
    assert_eq!(code, Some(0), "a `#[path]` module builds from the named file:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "named file\n",
        "the module that ran is the file `#[path]` names, not the one beside the root"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_path_attribute_inside_a_module_file_reads_beside_that_file() {
    // rustc reads a `#[path]` outside an inline block relative to the directory of
    // the file that carries it, and that is not the directory a by-name `mod name;`
    // beside it would search. `a.rs`'s `#[path = "b.rs"] mod inner;` names `b.rs`
    // beside `a.rs`, while its own `mod leaf;` would name `a/leaf.rs` — one file, two
    // answers to "where does this module live", and this build gave the attribute the
    // by-name answer: it read `a/b.rs`, so a crate that builds under rustc failed here
    // with `E0583` on a file that exists.
    //
    // Both candidates exist and both print, so the assertion is what the program
    // says: a loader that kept the old rule finds a file, builds, and prints the
    // module directory's line.
    let dir = std::env::temp_dir().join(format!("bustc-mod-nested-attr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("a")).expect("the module directory");
    std::fs::write(dir.join("main.rs"), "mod a;\n\nfn main() {\n    a::inner::where_from();\n}\n").expect("the root file");
    std::fs::write(dir.join("a.rs"), "#[path = \"b.rs\"]\npub mod inner;\n").expect("the declaring file");
    std::fs::write(dir.join("b.rs"), "pub fn where_from() { println!(\"beside the declaring file\"); }\n")
        .expect("the file the attribute names");
    std::fs::write(dir.join("a").join("b.rs"), "pub fn where_from() { println!(\"in the module directory\"); }\n")
        .expect("the decoy at the by-name directory");
    let out = std::env::temp_dir().join(format!("bustc-mod-nested-attr-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");
    let (code, stderr) = compile(&dir.join("main.rs"), &out);
    assert_eq!(code, Some(0), "a nested `#[path]` module builds from the file beside it:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "beside the declaring file\n",
        "the attribute is read against the declaring file's directory, not the module's"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_path_modules_children_are_searched_beside_that_file() {
    // A module a `#[path]` named is not a by-name module file, so rustc does not give
    // its children a directory named after its stem: `#[path = "x/impl.rs"] mod x;`
    // puts `x` in `x/`, and the `pub mod y;` inside `impl.rs` is `x/y.rs`. rustc
    // refuses the same crate when only `x/impl/y.rs` exists, which is the half that
    // makes this a rule and not a search of both places.
    //
    // Both files exist here and both print, so the answer is which one ran.
    let dir = std::env::temp_dir().join(format!("bustc-mod-attr-children-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("x").join("impl")).expect("both directories");
    std::fs::write(dir.join("main.rs"), "#[path = \"x/impl.rs\"]\nmod x;\n\nfn main() {\n    x::y::from();\n}\n")
        .expect("the root file");
    std::fs::write(dir.join("x").join("impl.rs"), "pub mod y;\n").expect("the module the attribute names");
    std::fs::write(dir.join("x").join("y.rs"), "pub fn from() { println!(\"beside the named file\"); }\n")
        .expect("the child beside it");
    std::fs::write(dir.join("x").join("impl").join("y.rs"), "pub fn from() { println!(\"under the stem directory\"); }\n")
        .expect("the decoy under the stem");
    let out = std::env::temp_dir().join(format!("bustc-mod-attr-children-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");
    let (code, stderr) = compile(&dir.join("main.rs"), &out);
    assert_eq!(code, Some(0), "a `#[path]` module's child is beside that file:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "beside the named file\n",
        "the child is looked up in the directory holding the file, not one named after its stem"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_mod_attribute_that_decides_nothing_is_accepted() {
    // `#[allow]` on a module decides a lint level and nothing about what the module
    // means, so it is accepted and reported rather than refused: an attributed `mod`
    // is not one refusal class, and a crate from crates.io writes both.
    let dir = std::env::temp_dir().join(format!("bustc-mod-allow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), "#[allow(unused)]\nmod a;\n\nfn main() { a::f(); }\n")
        .expect("the root file");
    std::fs::write(dir.join("a.rs"), "pub fn f() { println!(\"attributed module ran\"); }\n")
        .expect("the module file");
    let out = std::env::temp_dir().join(format!("bustc-mod-allow-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");
    let (code, stderr) = compile(&dir.join("main.rs"), &out);
    assert_eq!(code, Some(0), "an `#[allow]` on a module builds:\n{stderr}");
    assert!(stderr.contains("#[allow(unused)]"), "and is said out loud:\n{stderr}");
    // Accepted is not the same as dropped: the attributed `mod` still names the
    // file it names, so the program it built prints that file's line.
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "attributed module ran\n", "the module ran");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_chain_at_the_bound_builds_and_one_file_deeper_is_refused() {
    let out = std::env::temp_dir().join(format!("bustc-module-depth-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");

    // The bound counts `mod` files below the root: the root plus 64 of them is a
    // 65-file crate, and it builds.
    let at_bound = chain("at", 65);
    let (code, stderr) = compile(&at_bound.join("main.rs"), &out);
    assert_eq!(code, Some(0), "a 65-file crate must build:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "leaf\n",
        "the chain resolves through every file down to the innermost one"
    );

    let over = chain("over", 66);
    let (code, stderr) = compile(&over.join("main.rs"), &out);
    assert_eq!(code, Some(1), "a 66-file crate must be refused:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal must be coded:\n{stderr}");
    assert!(stderr.contains("more than 64 levels deep"), "the refusal must name the bound:\n{stderr}");

    // It is a depth, not a count: seventy modules beside the root are one level
    // each and all build.
    let wide = std::env::temp_dir().join(format!("bustc-module-depth-{}-wide", std::process::id()));
    let _ = std::fs::remove_dir_all(&wide);
    std::fs::create_dir_all(&wide).expect("a scratch directory");
    let mut root = String::new();
    for index in 0..70 {
        root.push_str(&format!("mod m{index};\n"));
        std::fs::write(wide.join(format!("m{index}.rs")), "pub fn leaf() { println!(\"wide\"); }\n")
            .expect("a sibling module");
    }
    root.push_str("\nfn main() {\n    m0::leaf();\n}\n");
    std::fs::write(wide.join("main.rs"), root).expect("the root file");
    let (code, stderr) = compile(&wide.join("main.rs"), &out);
    assert_eq!(code, Some(0), "seventy sibling modules are one level each and must build:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "wide\n", "and the sibling it calls is the one that ran");

    // And an inline `mod` is a level too: a chain wrapped in one inline module per
    // file reaches the bound at 34 files, where 33 build.
    let wrapped = std::env::temp_dir().join(format!("bustc-module-depth-{}-wrapped", std::process::id()));
    let _ = std::fs::remove_dir_all(&wrapped);
    std::fs::create_dir_all(&wrapped).expect("a scratch directory");
    std::fs::write(wrapped.join("main.rs"), "mod m0;\n\nfn main() {\n    m0::leaf();\n}\n").expect("the root file");
    let mut at = wrapped.clone();
    for level in 1..34 {
        let last = level + 1 == 34;
        let body = if last {
            "pub fn leaf() { println!(\"under\"); }\n".to_owned()
        } else {
            format!("mod inner {{\n    mod m{level};\n    pub use self::m{level}::leaf;\n}}\n\npub fn leaf() {{\n    inner::leaf();\n}}\n")
        };
        std::fs::write(at.join(format!("m{}.rs", level - 1)), body).expect("a file in the chain");
        at = at.join(format!("m{}", level - 1));
        if !last {
            at = at.join("inner");
        }
        std::fs::create_dir_all(&at).expect("a module directory");
    }
    let (code, stderr) = compile(&wrapped.join("main.rs"), &out);
    assert_eq!(code, Some(1), "an inline `mod` is a level, so 34 wrapped files must be refused:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal must be coded:\n{stderr}");

    // The same shape one file shorter builds, which is what makes the count above a
    // boundary rather than a shape this build never gets through.
    let under = std::env::temp_dir().join(format!("bustc-module-depth-{}-under", std::process::id()));
    let _ = std::fs::remove_dir_all(&under);
    std::fs::create_dir_all(&under).expect("a scratch directory");
    std::fs::write(under.join("main.rs"), "mod m0;\n\nfn main() {\n    m0::leaf();\n}\n").expect("the root file");
    let mut at = under.clone();
    for level in 1..33 {
        let last = level + 1 == 33;
        let body = if last {
            "pub fn leaf() { println!(\"under\"); }\n".to_owned()
        } else {
            format!("mod inner {{\n    mod m{level};\n    pub use self::m{level}::leaf;\n}}\n\npub fn leaf() {{\n    inner::leaf();\n}}\n")
        };
        std::fs::write(at.join(format!("m{}.rs", level - 1)), body).expect("a file in the chain");
        at = at.join(format!("m{}", level - 1));
        if !last {
            at = at.join("inner");
        }
        std::fs::create_dir_all(&at).expect("a module directory");
    }
    let (code, stderr) = compile(&under.join("main.rs"), &out);
    assert_eq!(code, Some(0), "33 wrapped files are 63 levels and must build:\n{stderr}");
    let ran = Command::new(out.join("chain")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "under\n",
        "one inline `mod` per file still reads and runs to the bottom"
    );
    let _ = std::fs::remove_dir_all(&under);

    let _ = std::fs::remove_dir_all(&wide);
    let _ = std::fs::remove_dir_all(&wrapped);
    let _ = std::fs::remove_dir_all(&at_bound);
    let _ = std::fs::remove_dir_all(&over);
    let _ = std::fs::remove_dir_all(&out);
}

/// A module file whose own header gates it off is an empty module, which is what
/// rustc makes of it: `log 0.4.22`'s `src/serde.rs` opens with
/// `#![cfg(feature = "serde")]`, and a build without that feature compiles it as a
/// module with no items. The body below would not type-check if it were lowered,
/// so a build that ignored the header fails here rather than reading the file.
#[test]
fn a_module_file_gated_off_by_its_header_contributes_no_items() {
    let dir = std::env::temp_dir().join(format!("bustc-mod-header-cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), "mod live;\nmod gated;\n\nfn main() {\n    println!(\"{}\", live::VALUE);\n}\n")
        .expect("the root file");
    std::fs::write(dir.join("live.rs"), "pub const VALUE: &str = \"live\";\n").expect("the live module");
    std::fs::write(
        dir.join("gated.rs"),
        "#![cfg(feature = \"on\")]\n\npub fn broken() -> u8 {\n    \"this is not a u8\"\n}\n",
    )
    .expect("the gated module");
    let out = std::env::temp_dir().join(format!("bustc-mod-header-cfg-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");

    let build = |cfg: &[&str]| {
        let mut cmd = Command::new(bustc());
        cmd.args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
            .args(["--error-format=json", "--out-dir"])
            .arg(&out);
        for spec in cfg {
            cmd.arg("--cfg").arg(spec);
        }
        cmd.arg(dir.join("main.rs")).output().expect("bustc runs")
    };

    // The feature is off, so the gated file contributes no items and the type
    // error in its body is never reached.
    let off = build(&[]);
    assert_eq!(off.status.code(), Some(0), "a gated-off module file is an empty module:\n{}", String::from_utf8_lossy(&off.stderr));
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "live\n", "the live module is what ran");

    // The feature is on, so the same file is lowered — and its body is refused. The
    // header decided, rather than the file having been skipped for existing.
    let on = build(&["feature=\"on\""]);
    assert_eq!(on.status.code(), Some(1), "a gated-on module file is lowered:\n{}", String::from_utf8_lossy(&on.stderr));
    let stderr = String::from_utf8_lossy(&on.stderr);
    assert!(stderr.contains("E0308"), "the body's type error is the one reported:\n{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}
