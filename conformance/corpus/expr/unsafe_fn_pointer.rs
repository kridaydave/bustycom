// kind = "pass"
// stdout = "Some(97)\nNone\nSome(98)\nSome(97)\nSome(97)\n"
// exit = 0
//
// `unsafe fn(..)` is a function pointer type of its own: it is nameable through an
// alias, it is a struct field's type, an `unsafe fn` item backs it, and a safe
// function or a safe pointer coerces into it. Its call needs a block.
// ---
type SearcherKindFn = unsafe fn(&[u8]) -> Option<usize>;

fn first(haystack: &[u8]) -> Option<usize> {
    if haystack.is_empty() {
        None
    } else {
        Some(haystack[0] as usize)
    }
}

unsafe fn second(haystack: &[u8]) -> Option<usize> {
    if haystack.len() < 2 {
        None
    } else {
        Some(haystack[1] as usize)
    }
}

struct Searcher {
    call: SearcherKindFn,
}

fn run(searcher: &Searcher, haystack: &[u8]) -> Option<usize> {
    let call = searcher.call;
    unsafe { call(haystack) }
}

fn main() {
    let head = Searcher { call: first };
    let next = Searcher { call: second };
    println!("{:?}", run(&head, b"abc"));
    println!("{:?}", run(&head, b""));
    println!("{:?}", run(&next, b"abc"));
    let safe: fn(&[u8]) -> Option<usize> = first;
    let widened: SearcherKindFn = safe;
    println!("{:?}", unsafe { widened(b"abc") });
    let direct: SearcherKindFn = first;
    println!("{:?}", unsafe { direct(b"abc") });
}
