// kind = "pass"
// stdout = "[1, 2, 3]\n[1, 2, 3]\n[4, 5]\n[\"a\", \"b\"]\n[\"a\", \"b\"]\n[]\n[1, 2, 3] [4, 5] [\"a\", \"b\"] []\n"
// exit = 0
//
// A `&Vec<T>` prints the vector and leaves it whole: `{:?}` of a borrow reads
// the pointee into a temporary, and a temporary the statement releases empties
// what the binding still owns — the print finished and the program aborted with
// `free(): double free detected in tcache 2`. **A printer borrows, and a deref of
// a borrow is the borrow's place.**
// ---
fn show(v: &Vec<u8>) {
    println!("{:?}", v);
}

fn show_text(v: &Vec<String>) {
    println!("{:?}", v);
}

fn main() {
    let v: Vec<u8> = vec![1u8, 2, 3];
    println!("{:?}", &v);
    show(&v);
    let n: Vec<i32> = vec![4, 5];
    println!("{:?}", &n);
    let t: Vec<String> = vec![String::from("a"), String::from("b")];
    println!("{:?}", &t);
    show_text(&t);
    let empty: Vec<u8> = Vec::new();
    println!("{:?}", &empty);
    println!("{:?} {:?} {:?} {:?}", v, n, t, empty);
}
