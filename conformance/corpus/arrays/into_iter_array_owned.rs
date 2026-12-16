// kind = "pass"
// stdout = "lit a\ndrop a\nlit b\ndrop b\nown p\ndrop p\nown q\ndrop q\nsum 12 count 3\nkept 2 m\nfield f\nfield g\nborrowed r 2\nborrowed s 2\n"
// exit = 0
//
// `arr.into_iter()` over an array by value. Under edition 2024 rustc's
// `IntoIterator for [T; N]` hands the elements themselves, so a chain rooted there
// owns each element once: the walk moves it out of the array, the binding releases it
// at the end of its turn, and the array's own storage is never dropped over an element
// that went. Reading the elements through a made slice instead — which is what this
// build did — copied the words out while the array kept them, and the copy and the
// array both freed the same buffer: `for w in words.into_iter()` aborted with
// `free(): double free detected`.
//
// The `Word`'s `Drop` is what makes a second release observable as output rather than
// as a crash on some allocators, and the `String` chain above it (`collect`) is the
// shape that materialises a vector from the walk, so it is the one that would keep a
// copy alive. The last two lines are the borrowing form, unchanged.
// ---
struct Word(String);

impl Drop for Word {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Holder {
    arr: [String; 2],
}

fn main() {
    for w in [Word(String::from("a")), Word(String::from("b"))].into_iter() {
        println!("lit {}", w.0);
    }

    let words = [Word(String::from("p")), Word(String::from("q"))];
    for w in words.into_iter() {
        println!("own {}", w.0);
    }

    let nums = [1u8, 2, 3];
    let doubled: u8 = nums.into_iter().map(|n| n * 2).sum();
    println!("sum {} count {}", doubled, nums.into_iter().count());

    let names = [String::from("m"), String::from("n")];
    let kept: Vec<String> = names.into_iter().collect();
    println!("kept {} {}", kept.len(), kept[0]);

    let h = Holder { arr: [String::from("f"), String::from("g")] };
    for s in h.arr.into_iter() {
        println!("field {}", s);
    }

    let borrowed = [String::from("r"), String::from("s")];
    for s in &borrowed {
        println!("borrowed {} {}", s, borrowed.len());
    }
}
