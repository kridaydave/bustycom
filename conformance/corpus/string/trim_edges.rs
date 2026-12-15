// kind = "pass"
// stdout = "[pad  ][  pad][pad]\n[x \n][\t x]\n[]0\n[mixed \t edges]\n"
// exit = 0
//
// `trim`, `trim_start` and `trim_end`: one runtime leaf that strips the ASCII
// whitespace set (space, tab, newline, carriage return, vertical tab, form feed) from
// both edges, the leading edge only, or the trailing edge only. The three answers are
// printed from the same source in the first line, so a build that answered all three
// with `trim` shows it there — `trim_start` keeping its trailing spaces and `trim_end`
// its leading ones is the whole distinction, and only the middle line has a tab and a
// newline in it to strip. `[]0` is the all-whitespace string: two edges that meet
// must not run past each other. The last line is a `String` receiver, which reaches
// these through the view `Deref` hands out, and it keeps the tab inside the text.
// ---
fn main() {
    let s = "  pad  ";
    println!("[{}][{}][{}]", s.trim_start(), s.trim_end(), s.trim());
    let owned = String::from("\t x \n");
    println!("[{}][{}]", owned.trim_start(), owned.trim_end());
    println!("[{}]{}", "   ".trim_start(), "   ".trim_end().len());
    println!("[{}]", "mixed \t edges\r\n".trim_end());
}
