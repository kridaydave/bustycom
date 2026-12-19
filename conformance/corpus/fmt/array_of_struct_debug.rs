// kind = "pass"
// stdout = "[Point { x: 1, y: true }, Point { x: 2, y: false }]\n[\n    Point {\n        x: 1,\n        y: true,\n    },\n    Point {\n        x: 2,\n        y: false,\n    },\n]\nRowDebug { name: \"r\", xs: [7, 8, 9] }\nRowDebug {\n    name: \"r\",\n    xs: [\n        7,\n        8,\n        9,\n    ],\n}\n[1, 2, 3]\n"
// exit = 0
//
// An array whose element has its own `Debug`: the loop prints each element
// through the impl, so the derived shape appears inside the brackets in both
// forms — the compact `Point { x: 1, y: true }` and the alternate multi-line
// one. The first two lines are the array printed at the top of a format
// argument, not through a derive, which is the shape BUST-227 wrote and lost.
// The struct field `xs: [i64; 3]` prints through the derive's own walk, and the
// last line is a bare `array` field read with no derive in sight.
// ---
#[derive(Debug)]
struct Point {
    x: i64,
    y: bool,
}

struct Row {
    name: &'static str,
    xs: [i64; 3],
}

#[derive(Debug)]
struct RowDebug {
    name: &'static str,
    xs: [i64; 3],
}

fn main() {
    let points = [Point { x: 1, y: true }, Point { x: 2, y: false }];
    println!("{:?}", points);
    println!("{:#?}", points);
    let row = RowDebug { name: "r", xs: [7, 8, 9] };
    println!("{:?}", row);
    println!("{:#?}", row);
    let bare = Row { name: "b", xs: [1, 2, 3] };
    println!("{:?}", bare.xs);
}
