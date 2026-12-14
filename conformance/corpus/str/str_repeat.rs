// kind = "pass"
// stdout = "[]\n[ab]\n[\u00e9\u00e9\u00e9]\n[]\nlen=80\n[xyxyxyxy]\nkept=abababababababababababababababab\n"
// exit = 0
//
// `str::repeat`: `n` copies of the text in one fresh buffer. The boundaries are
// the count zero (`[]`, not a crash), one, a text that is not ASCII (the copy is
// bytes, so a multi-byte scalar repeats whole and `ééé` is six bytes), an empty
// text (`[]` at any count), and a run long enough that the buffer is a real
// allocation rather than a literal.
//
// The owned answer is read after the source's buffer has been reused by the churn
// below, so an answer that shared its source would print the churn's text.
// ---
fn main() {
    println!("[{}]", "ab".repeat(0));
    println!("[{}]", "ab".repeat(1));
    println!("[{}]", "é".repeat(3));
    println!("[{}]", "".repeat(9));
    println!("len={}", "-".repeat(80).len());

    let n = 4;
    println!("[{}]", String::from("xy").repeat(n));

    let kept: String = {
        let source = String::from("abababababababab");
        source.repeat(2)
    };
    let mut i = 0;
    while i < 30 {
        let stolen = String::from("cccccccccccccccccccccccccccccccc");
        let _ = stolen.len();
        i += 1;
    }
    println!("kept={}", kept);
}
