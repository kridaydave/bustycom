// kind = "pass"
// stdout = "boundary 0 true\nboundary 1 true\nboundary 2 false\nboundary 3 true\nboundary 4 false\nboundary 5 false\nboundary 6 true\nboundary 7 false\nboundary 8 false\nboundary 9 false\nboundary 10 true\nboundary 11 true\npast false\nstart true\n1 2 3 4 1 \nas 10\nstring true true false\n"
// exit = 0
// ---
fn main() {
    let text = "aé€😀z";
    let mut index = 0;
    while index <= text.len() {
        println!("boundary {} {}", index, text.is_char_boundary(index));
        index += 1;
    }
    println!("past {}", text.is_char_boundary(text.len() + 3));
    println!("start {}", text.is_char_boundary(0));
    for scalar in text.chars() {
        print!("{} ", scalar.len_utf8());
    }
    println!("");
    println!("as {}", 'a'.len_utf8() + 'é'.len_utf8() + '€'.len_utf8() + '😀'.len_utf8());
    let owned = String::from("héllo");
    println!("string {} {} {}", owned.is_char_boundary(0), owned.is_char_boundary(1), owned.is_char_boundary(2));
}
