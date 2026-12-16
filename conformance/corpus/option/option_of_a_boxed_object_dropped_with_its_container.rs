// kind = "pass"
// stdout = "probe inner probe\n3 outer true\nholder dropped\n4 second true\nempty dropped\n5 7 true\nnested dropped\n6 true\ntuple dropped\ndone\n"
// exit = 0
//
// `Option<Box<dyn Error + Send + Sync>>` held by a struct, by a struct inside a
// struct, and by a tuple, and dropped with its container. The option's payload is
// two words, and rustc's layout for it has no tag: `None` is the null data word, so
// the option is spelled as the pair itself. The release that runs at the
// container's end read a tag member out of that pair — the data pointer's low byte
// as the flag, and the table word beside it as the payload — so it called the
// vtable as if it were the dropper and segfaulted after printing every line the
// program had. The `None` control never takes that arm, which is why a build with
// the defect passes a case that only holds `None`.
//
// Each container is dropped inside its own block and a line is printed after it, so
// a release that crashes or aborts cannot hide behind the program's exit, and the
// object is printed by ownership first so a release that freed the payload too
// early, or nothing at all, reads differently from the right answer.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Inner {
    msg: String,
}

impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "inner {}", self.msg)
    }
}

impl Error for Inner {}

struct Holder {
    tag: i64,
    msg: String,
    source: Option<Box<dyn Error + Send + Sync>>,
}

struct Outer {
    tag: i64,
    inner: Holder,
}

fn main() {
    let owned: Option<Box<dyn Error + Send + Sync>> = Some(Box::new(Inner { msg: String::from("probe") }));
    match owned {
        Some(error) => println!("probe {}", error),
        None => println!("none"),
    }
    {
        let built = Holder {
            tag: 3,
            msg: String::from("outer"),
            source: Some(Box::new(Inner { msg: String::from("in") })),
        };
        println!("{} {} {}", built.tag, built.msg, built.source.is_some());
    }
    println!("holder dropped");
    {
        let empty = Holder { tag: 4, msg: String::from("second"), source: None };
        println!("{} {} {}", empty.tag, empty.msg, empty.source.is_none());
    }
    println!("empty dropped");
    {
        let nested = Outer {
            tag: 5,
            inner: Holder {
                tag: 7,
                msg: String::from("nested"),
                source: Some(Box::new(Inner { msg: String::from("deep") })),
            },
        };
        println!("{} {} {}", nested.tag, nested.inner.tag, nested.inner.source.is_some());
    }
    println!("nested dropped");
    {
        let pair: (i64, Option<Box<dyn Error + Send + Sync>>) =
            (6, Some(Box::new(Inner { msg: String::from("tuple") })));
        println!("{} {}", pair.0, pair.1.is_some());
    }
    println!("tuple dropped");
    println!("done");
}
