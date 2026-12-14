// kind = "pass"
// stdout = "97 true true\n95 false true\n49 false true\n233 true true\n937 true true\n20013 true true\n38 false false\n"
// exit = 0
// notes = "`unicode-ident` 1.0.27, vendored byte for byte from crates.io (the crate archive is sha256 a2c754d6c33795a1…, the checksum `fixtures/distance-tree/Cargo.lock` pins; per-file hashes are in the comment below) and built as an rlib by whichever compiler is behind `RUSTC=`. The program proves the rlib is consumed and not merely written: it runs the dependency's own Unicode trie, so a borrowed symbol would cross the two booleans, and `_` and `1` separate `is_xid_start` from `is_xid_continue`. The copy is frozen: it is this case's oracle, not a dependency the repo tracks, so a newer unicode-ident means re-cutting the case from that version, never patching this one"
//
// The census's gap was that the distance tree's compiled crates were all
// `consumable: false`: nothing linked one, so "compiled" meant "an object was
// written", not "the object works". This case is the smallest of those crates
// (`unicode-ident`, 1.0.27) linked into a binary this compiler also compiles and
// runs, and it fails on any of the three rungs that make that true — the
// dependency's image has to carry `is_xid_start` and `is_xid_continue` with their
// symbols, the link has to pull those objects out of the archive, and the two
// compilers have to agree on what the trie answers.
//
// Provenance: every file below is unmodified from the published crate. From
// crates.io, `unicode-ident` 1.0.27, archive sha256
// a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563:
//
//   Cargo.toml             c0e96a9c7ee62f5f9ab12de69e0ad44826ad753911d47638f605c936f7ea2c1c
//   src/lib.rs             791145588ec0a58595868a0de11df90b31ecdbcd5142e1aaa8cdaad12aaf3783
//   src/tables.rs          88cc4f427e7335cda9549cf07e3068a78c53f54804ae3057f184295872eb40a4
//   LICENSE-APACHE         62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a
//   LICENSE-MIT            23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3
//   LICENSE-UNICODE        f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1
//
// The licences are read into the program rather than left beside it: this rig
// refuses a file no compiler reads, and it is right to, so the three texts are
// `include_str!`d and a missing licence is a build failure instead of a silent
// gap. The crate is MIT OR Apache-2.0, and its tables carry the Unicode-3.0
// licence; the program prints nothing of them.
//
// The dependency ships its own unmodified manifest, so the case compiles the
// crate as crates.io publishes it; the root manifest `exclude`s it from the
// workspace because a member's dev-dependencies (`fst`, `rand`, `criterion`) are
// resolved even when nothing builds them, and those are not vendored here.
// ---
const LICENCE_APACHE: &str = include_str!("unicode-ident/LICENSE-APACHE");
const LICENCE_MIT: &str = include_str!("unicode-ident/LICENSE-MIT");
const LICENCE_UNICODE: &str = include_str!("unicode-ident/LICENSE-UNICODE");

fn main() {
    for ch in "a_1éΩ中&".chars() {
        println!("{} {} {}", ch as u32, unicode_ident::is_xid_start(ch), unicode_ident::is_xid_continue(ch));
    }
    let _licences = (LICENCE_APACHE, LICENCE_MIT, LICENCE_UNICODE);
}
