// kind = "pass"
// stdout = "[1, 2, 3, 4]\n[1, 9, 3, 4] true\n[104, 101, 108, 108, 111]\n104\n7 300\n[104, 195] 2\ntrue\n"
// exit = 0
//
// `as_ptr` is the buffer word of a sequence, and every receiver rustc declares
// it for is here: a `Vec` place, a `String` place and a borrowed `str` are the
// same two words a slice is, so the pointer is that word read where the sequence
// stands and copied nowhere. `as_mut_ptr` is the same word behind a writable
// binding, and the byte written through it lands in the vector the program still
// owns. The two receivers rustc's `&self`/`&mut self` signatures make legal —
// `&Vec<u8>` and `&String` — answer the same address as the owned binding, and
// the element width travels with the sequence (`&Vec<u16>` first element is 7,
// the second 300), so the pointer is of the element type and not of bytes.
//
// The last line is the identity the two shapes share: a `&Vec`'s address is the
// owned vector's, because the reference names the same buffer rather than a copy
// of it.
// ---
fn first_byte(text: &String) -> u8 {
    unsafe { *text.as_ptr() }
}

fn first_in(seq: &Vec<u16>) -> u16 {
    unsafe { *seq.as_ptr() }
}

fn main() {
    let mut numbers = vec![1u8, 2, 3, 4];
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(numbers.as_ptr(), numbers.len()) };
    println!("{:?}", bytes);

    let writable = numbers.as_mut_ptr();
    unsafe {
        *writable.add(1) = 9;
    }
    println!("{:?} {}", numbers, numbers.as_ptr() == writable);

    let text = String::from("hello");
    let view: &[u8] = unsafe { std::slice::from_raw_parts(text.as_ptr(), text.len()) };
    println!("{:?}", view);
    println!("{}", first_byte(&text));

    let wide = vec![7u16, 300];
    println!("{} {}", first_in(&wide), unsafe { *wide.as_ptr().add(1) });

    let borrowed: &str = "héllo";
    let head: &[u8] = unsafe { std::slice::from_raw_parts(borrowed.as_ptr(), 2) };
    println!("{:?} {}", head, head.len());

    let shared: &Vec<u8> = &numbers;
    println!("{}", shared.as_ptr() == numbers.as_ptr());
}
