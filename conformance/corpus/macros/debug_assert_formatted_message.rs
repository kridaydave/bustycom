// kind = "pass"
// stdout = "40 avx2 {literal}\n"
// exit = 0
//
// `debug_assert!`'s message is a format string with arguments, as it is rustc's:
// the positional `{}` and `{:?}`, the inline `{name}`, the literal `{{`/`}}` and the
// `debug_assert_eq!` sibling all read here. Every check holds, so nothing is written
// to stderr and the program reaches its own print — the line rustc prints too.
//
// Promoted from a refusal in the same stretch as its failing sibling
// `debug_assert_formatted_message_panic.rs`: a message carrying a brace used to be
// refused by name, because the panic sink had no format string to write.
// ---
fn main() {
    let len = 40usize;
    let name = "avx2";
    debug_assert!(len >= 32, "haystack has length {}, but must be at least {}", len, 32usize);
    debug_assert!(len >= 32, "vector {name:?} needs {} lanes", 32usize);
    debug_assert_eq!(len, 40, "len was {}", len);
    debug_assert_ne!(len, 41, "len was {} with {{braces}}", len);
    assert!(len >= 32, "assert formats too: {:?}", name);
    println!("{} {} {{literal}}", len, name);
}
