// kind = "pass"
// stdout = "97 true true\n95 false true\n49 false true\n233 true true\n937 true true\n20013 true true\n38 false false\n"
// exit = 0
// notes = "`unicode-ident` 1.0.27 is vendored byte for byte from crates.io (src/lib.rs sha256 791145588ec0a585…, src/tables.rs 88cc4f427e7335cd…, the crate archive a2c754d6c33795a1… that `fixtures/distance-tree/Cargo.lock` pins) and built as an rlib by whichever compiler is behind `RUSTC=`. The program proves the rlib is consumed and not merely written: it runs the dependency's own Unicode trie, so a borrowed symbol would cross the two booleans, and `_` and `1` separate `is_xid_start` from `is_xid_continue`"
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
// The dependency ships its own unmodified manifest, so the case compiles the
// crate as crates.io publishes it; the root manifest `exclude`s it from the
// workspace because a member's dev-dependencies (`fst`, `rand`, `criterion`) are
// resolved even when nothing builds them, and those are not vendored here.
// ---
fn main() {
    for ch in "a_1éΩ中&".chars() {
        println!("{} {} {}", ch as u32, unicode_ident::is_xid_start(ch), unicode_ident::is_xid_continue(ch));
    }
}
