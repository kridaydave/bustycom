// kind = "pass"
// stdout = "owned_outlives_its_source 1\nowned_ignores_the_twin 1\ntwin_moved_on 1\nborrowed_reads_its_source 1\nborrowed_source_kept_its_length 1\nowned_eq_borrowed 1\nowned_clone_equal 1\nborrowed_clone_equal 1\nowned_text yo\nowned_text_view yo\n"
// exit = 0
//
// `Cow::Owned` of a `Vec<u8>` into a `Cow<[u8]>`, and the two halves it settles.
//
// rustc's owned half of `Cow<[u8]>` is `<[u8] as ToOwned>::Owned`, a `Vec<u8>`;
// the floor declares `Owned(String)` because text is the `B` that declaration was
// written for, so a build that reads the declaration alone refuses the byte
// vector with `expected String, found Vec<u8>`. `str/cow_borrowed_owned.rs` builds
// the text half and `crate/cow_bytes_compares.rs` builds both halves of every
// comparison; this case builds the byte one and says which property each row
// observes:
//
//   owned_outlives_its_source        the vector is moved into the `Cow` and
//                                    dropped at the end of its block, and the
//                                    bytes are still there
//   owned_ignores_the_twin           a second vector holding the same bytes is
//                                    mutated after the construction, and the
//                                    owned bytes do not move with it
//   twin_moved_on                    ... the second vector really changed
//   borrowed_reads_its_source        a `Cow::Borrowed` of the same bytes compares
//                                    against them
//   borrowed_source_kept_its_length  the borrow leaves its vector usable, where
//                                    the move above ends its block
//   owned_eq_borrowed                the two halves of one `Cow` compare with
//                                    each other
//   owned_clone_equal                `Clone` copies the owned half's bytes
//   borrowed_clone_equal             ... and the borrowed half's two words
//   owned_text / owned_text_view     a text `Cow`'s owned half still prints
//
// A refusal is not the answer: rustc compiles this and prints what the header
// records, so a build that refuses the owned construction fails the case by name.
// ---
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let want: &[u8] = &[1u8, 2u8];

    let owned: Cow<[u8]>;
    {
        let mut source: Vec<u8> = Vec::new();
        source.push(1u8);
        source.push(2u8);
        owned = Cow::Owned(source);
    }
    truth("owned_outlives_its_source", owned == want);

    let mut twin: Vec<u8> = Vec::new();
    twin.push(1u8);
    twin.push(2u8);
    let kept: Cow<[u8]> = Cow::Owned(twin.clone());
    twin.push(3u8);
    truth("owned_ignores_the_twin", kept == want);
    truth("twin_moved_on", twin.len() == 3);

    let mut held: Vec<u8> = Vec::new();
    held.push(1u8);
    held.push(2u8);
    let borrowed: Cow<[u8]> = Cow::Borrowed(&held[..]);
    truth("borrowed_reads_its_source", borrowed == want);
    truth("borrowed_source_kept_its_length", held.len() == 2);

    truth("owned_eq_borrowed", owned == borrowed);
    let copy = owned.clone();
    truth("owned_clone_equal", copy == owned);
    truth("borrowed_clone_equal", borrowed.clone() == borrowed);

    let text: Cow<str> = Cow::Owned(String::from("yo"));
    println!("owned_text {}", text);
    println!("owned_text_view {}", text.as_ref());
}
