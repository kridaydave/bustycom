// kind = "pass"
// stdout = "took a\ndrop a\ntook b\ndrop b\nmoved x\nmoved y\nsaw p\ndrop p\nsaw q\ndrop q\ndrop r\nafter the break\ndrop s\ndrop t\ndrop u\nkept t\nborrowed m 1\nborrowed n 1\n"
// exit = 0
//
// `for x in [A, B]` by value, with an element that owns a `String`: each element moves
// into the binding in turn, the binding is released at the end of its own turn, and the
// elements the loop never reached still belong to the array. The `break` and the
// `return` are the two exits that must leave that tail to go, and the `Word`'s `Drop`
// prints where each one happens; the borrowing form at the end is unchanged.
// ---
struct Word(String);

impl Drop for Word {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    for w in [Word(String::from("a")), Word(String::from("b"))] {
        println!("took {}", w.0);
    }

    let owned = [String::from("x"), String::from("y")];
    for s in owned {
        println!("moved {}", s);
    }

    // A `break` leaves the array's untouched tail to go: the loop bound one element
    // per turn and dropped it at the end of that turn, and the ones it never reached
    // are still the array's.
    for w in [Word(String::from("p")), Word(String::from("q")), Word(String::from("r"))] {
        println!("saw {}", w.0);
        if w.0 == "q" {
            break;
        }
    }
    println!("after the break");

    // A `return` out of the body releases the tail the same way.
    println!("kept {}", keep());

    // The borrowing form still hands out references, and still owns nothing.
    let borrowed = [String::from("m"), String::from("n")];
    for s in &borrowed {
        println!("borrowed {} {}", s, s.len());
    }
}

fn keep() -> String {
    for w in [Word(String::from("s")), Word(String::from("t")), Word(String::from("u"))] {
        if w.0 == "t" {
            return w.0.clone();
        }
    }
    String::new()
}
