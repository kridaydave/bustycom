// A field moved out of a struct, the rest of the struct still read afterwards.
struct Record {
    name: String,
    score: i32,
}
fn main() {
    let record = Record { name: String::from("ada"), score: 91 };
    let owned = record.name;
    println!("{} {}", owned, record.score);
    let mut later = record.score;
    later += 1;
    println!("{later} {}", owned.len());
}
