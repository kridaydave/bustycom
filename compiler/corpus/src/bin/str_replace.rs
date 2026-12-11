pub fn main() {
    println!("{}", "a$$b$$$c".replace("$$", "X"));
    println!("{}", "hello world".replace("o", "0"));
    println!("{}", "aaa".replace("a", "bb"));
    println!("{}", "no hit here".replace("z", "q"));
    println!("{}", "abc".replace("abc", ""));
    println!("{}", "x".replace("x", "yy"));
}
