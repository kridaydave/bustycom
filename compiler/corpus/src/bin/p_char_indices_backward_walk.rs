// `str::CharIndices` walked from the back, with the index a front walk would
// have reported, beside `nth` and `last` from the front. Every line is what rustc
// prints.

fn main() {
    let mut ci = "aé".char_indices();
    println!("{:?}", ci.next_back());
    println!("{:?}", ci.next());
    println!("{:?}", ci.next_back());
    println!("{:?}", "héllo".char_indices().nth(1));
    println!("{:?}", "héllo".char_indices().last());
}
