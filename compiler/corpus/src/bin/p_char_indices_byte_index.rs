// `CharIndices` through a bound and through a loop, with a two-byte scalar
// ahead of the second index: a `char` count would print 1 there.

// A multi-byte scalar first: the second index must be 2, the byte after `é`,
// not 1, which is where a `char` count would put it.
fn first_index<I: Iterator<Item = (usize, char)>>(it: I) -> usize {
    let mut at = 999;
    for pair in it {
        at = pair.0;
    }
    at
}

fn main() {
    println!("{}", first_index("éa".char_indices()));
    for pair in "éa".char_indices() {
        println!("{} {}", pair.0, pair.1);
    }
}
