// kind = "pass"
// stdout = "3\n128 255 65\n"
// exit = 0
// notes = "`include_bytes!` folds `blob.bin` to the file's own bytes: `0x80` and `0xff` arrive as 128 and 255 and the length is the file's, so a fold that round-tripped the blob through text would widen it or substitute for the invalid lead"
// ---
fn main() {
    let blob = include_bytes!("blob.bin");
    println!("{}", blob.len());
    println!("{} {} {}", blob[0], blob[1], blob[2]);
}
