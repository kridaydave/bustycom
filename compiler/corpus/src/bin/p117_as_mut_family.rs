//! `as_mut` on the containers a crate mutates through: a `Vec`'s slice view, the
//! register itself (`AsMut<Vec<T>>`'s reflexive answer), a `String`'s text as a
//! `&mut str`, and an `Option`'s payload — each asserted by what a write through
//! the view leaves behind, not by the call resolving.

fn push_into(target: &mut Vec<u8>, value: u8) {
    target.push(value);
}

fn main() {
    // `&mut Vec<u8>`: the reflexive `AsMut<Vec<T>>`, which is the register itself.
    let mut values: Vec<u8> = vec![1];
    {
        let register: &mut Vec<u8> = values.as_mut();
        push_into(register, 2);
        push_into(register, 3);
    }
    println!("register {:?}", values);

    // `&mut [u8]`: the element view, written through.
    let mut numbers: Vec<u8> = vec![4, 5, 6];
    {
        let bytes: &mut [u8] = numbers.as_mut();
        bytes[0] = 9;
        bytes[2] = 7;
    }
    println!("bytes {:?}", numbers);

    // `String::as_mut` hands the text back as a `&mut str`, so a byte writes
    // through to the string's own buffer.
    let mut text = String::from("abc");
    {
        let view: &mut str = text.as_mut();
        let bytes = unsafe { view.as_bytes_mut() };
        bytes[0] = b'X';
    }
    println!("text {}", text);

    // The same view read back: length after the write.
    {
        let view: &mut str = text.as_mut();
        println!("length {}", view.len());
    }

    // `Option::as_mut`, the member of the family that already answered.
    let mut maybe: Option<u8> = Some(1);
    match maybe.as_mut() {
        Some(value) => {
            *value = *value + 41;
            println!("some {}", value);
        }
        None => println!("none"),
    }
    println!("after {:?}", maybe);
}
