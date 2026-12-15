// kind = "pass"
// stdout = "false true 7 2 ab! none 8\n"
// exit = 0
//
// `Option::map_or(default, f)`: the payload through `f` where the tag is set, the
// default value where it is not. rustc's bound is `FnOnce(T) -> U` — the payload
// by value, not the reference `filter` takes — and both arms answer the *default's*
// type, so a reference payload is matched out of (`|&b|`) and a `String` payload is
// moved into the closure. memchr's `get(..).map_or(true, |&b| ..)` is the shape.
// ---
fn double(x: u32) -> u32 {
    x * 2
}

fn main() {
    let haystack = [3u8, 4, 5];
    let needle = 4u8;
    let hit = haystack.get(1).map_or(true, |&b| b != needle);
    let miss = haystack.get(9).map_or(true, |&b| b != needle);
    let none: Option<u32> = None;
    let no_text: Option<String> = None;
    println!(
        "{} {} {} {} {} {} {}",
        hit,
        miss,
        none.map_or(7, |v| v + 1),
        Some(1u32).map_or(7, |v| v + 1),
        Some(String::from("ab")).map_or(String::from("none"), |s| s + "!"),
        no_text.map_or(String::from("none"), |s| s + "!"),
        Some(4u32).map_or(0, double),
    );
}
