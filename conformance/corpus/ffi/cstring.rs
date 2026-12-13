// kind = "pass"
// stdout = "str=5 first=104 term=0\nvec=2 high=-56\nslice=2 string=2\nnul=1 display=nul byte found in provided data at position: 1\ndebug=NulError(1, [104, 0, 105])\ncopy_eq=true copy_len=4\nbytes=1 tail=121\nempty=0 nul=0\nlooped=5000\n"
// exit = 0
//
// `std::ffi::CString`: the buffer, the address and the destructor a crate that
// hands a C library a NUL-terminated string needs. Every line is what rustc
// prints for the same source, so the case pins the model's observable behaviour
// and not only that it compiles.
//
// The four argument shapes are the ones serde_core's `CStringVisitor` writes —
// a `&str`, a `Vec<u8>`, a `&[u8]` and a `String` — because rustc's `new` takes
// `Into<Vec<u8>>` and this build's takes the bytes and reads each of those into
// them at the call site. `as_ptr` answers `*const i8`, which is `c_char`'s
// signedness on this target — the byte 200 reads -56 through it in both
// compilers, and that is the half of the ABI a `*const u8` would have got wrong.
//
// Where this build's value is not rustc's — the payload's terminator sits in the
// vector's spare capacity rather than in its length, `into_bytes` copies instead
// of handing the buffer over, and the destructor is the vector's own, so the
// loop at the end returns every buffer it takes. The campaign measured that
// rather than assumed it, at 5,000 and 500,000 constructions.
// ---
use std::ffi::CString;

fn main() {
    match CString::new("hello") {
        Ok(text) => {
            let view = text.to_bytes();
            let pointer = text.as_ptr();
            unsafe {
                println!("str={} first={} term={}", view.len(), *pointer, *pointer.add(5));
            }
        }
        Err(error) => println!("str refused: {}", error),
    }

    let mut buffer: Vec<u8> = Vec::new();
    buffer.push(104);
    buffer.push(200);
    match CString::new(buffer) {
        Ok(text) => {
            let view = text.as_bytes();
            let pointer = text.as_ptr();
            unsafe {
                println!("vec={} high={}", view.len(), *pointer.add(1));
            }
        }
        Err(error) => println!("vec refused: {}", error),
    }

    let bytes: &[u8] = b"xy";
    let from_slice = CString::new(bytes).unwrap();
    let from_string = CString::new(String::from("xy")).unwrap();
    let slice_view = from_slice.to_bytes();
    let string_view = from_string.to_bytes();
    println!("slice={} string={}", slice_view.len(), string_view.len());

    let mut with_nul: Vec<u8> = Vec::new();
    with_nul.push(104);
    with_nul.push(0);
    with_nul.push(105);
    match CString::new(with_nul) {
        Ok(_) => println!("nul=0 accepted"),
        Err(error) => {
            println!("nul={} display={}", error.nul_position(), error);
            println!("debug={:?}", error);
        }
    }

    let original = CString::new(b"copy").unwrap();
    let copy = original.clone();
    let copy_view = copy.to_bytes();
    println!("copy_eq={} copy_len={}", copy == original, copy_view.len());

    let taken = CString::new(b"y").unwrap().into_bytes();
    println!("bytes={} tail={}", taken.len(), taken[0]);

    let empty = CString::new("").unwrap();
    let empty_view = empty.to_bytes();
    println!("empty={} nul={}", empty_view.len(), unsafe { *empty.as_ptr() });

    let mut index = 0;
    while index < 5000 {
        let fresh = CString::new("loop");
        match fresh {
            Ok(text) => {
                let seen = text.to_bytes();
                if seen.len() != 4 {
                    println!("loop length {} at {}", seen.len(), index);
                }
            }
            Err(_) => println!("loop refused at {}", index),
        }
        index += 1;
    }
    println!("looped={}", index);
}

