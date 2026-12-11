// kind = "pass"
// stdout = "aXbX$c\nhell0 w0rld\nbbbbbb\nno hit here\n\nyy\n"
// exit = 0
//
// see compiler/corpus/src/bin/str_replace.rs for the same program
// ---
pub fn main() {
    println!("{}", "a$$b$$$c".replace("$$", "X"));
    println!("{}", "hello world".replace("o", "0"));
    println!("{}", "aaa".replace("a", "bb"));
    println!("{}", "no hit here".replace("z", "q"));
    println!("{}", "abc".replace("abc", ""));
    println!("{}", "x".replace("x", "yy"));
}
