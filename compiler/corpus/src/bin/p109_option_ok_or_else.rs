//! `Option::ok_or_else`: the payload where there is one, the closure's error
//! where there is not — and the closure runs on the empty arm alone, so a call
//! the `Some` path never makes is the difference from `ok_or`.

type Res<T> = Result<T, String>;

fn from_a_str(o: Option<&str>) -> Res<&str> {
    o.ok_or_else(|| String::from("no argument"))
}

fn widened(o: Option<i32>, flag: char) -> Result<i32, String> {
    o.ok_or_else(|| {
        let mut text = String::from("missing ");
        text.push(flag);
        text
    })
}

fn carried(o: Option<u8>) -> Result<u8, String> {
    let value = o.ok_or_else(|| String::from("carried"))?;
    Ok(value + 1)
}

fn counted(o: Option<char>, calls: &mut i32) -> Result<char, i32> {
    o.ok_or_else(|| {
        *calls = *calls + 1;
        -1
    })
}

fn main() {
    match from_a_str(Some("hi")) {
        Ok(value) => println!("some {}", value),
        Err(error) => println!("none {}", error),
    }
    match from_a_str(None) {
        Ok(value) => println!("some {}", value),
        Err(error) => println!("none {}", error),
    }
    match widened(Some(7), '!') {
        Ok(value) => println!("wide {}", value),
        Err(error) => println!("wide {}", error),
    }
    match widened(None, '?') {
        Ok(value) => println!("wide {}", value),
        Err(error) => println!("wide {}", error),
    }
    match carried(Some(4)) {
        Ok(value) => println!("carried {}", value),
        Err(error) => println!("carried {}", error),
    }
    let mut calls = 0;
    match counted(Some('x'), &mut calls) {
        Ok(value) => println!("lazy {} calls {}", value, calls),
        Err(error) => println!("lazy {} calls {}", error, calls),
    }
    match counted(None, &mut calls) {
        Ok(value) => println!("lazy {} calls {}", value, calls),
        Err(error) => println!("lazy {} calls {}", error, calls),
    }
    println!("calls {}", calls);
}
