// kind = "pass"
// stdout = "item 1\ndropD 1\nitem 2\ndropD 2\nafter consume\nturn 3\ndropD 3\ndropD 4\ndropD 5\nafter break\nnext 6\ndropD 6\nafter into_iter\ndropD 7\ndropD 8\ndropD 9\ncleared len 0\npushed len 1\ndropD 10\npopped 12\ndropD 12\nafter pop len 1\ndropD 11\ndropD 13\ndropD 14\nreassigned len 0\nheld 7 2\ndropD 15\ndropD 16\ndone\n"
// exit = 0
//
// A `Vec<E>` releases the elements it still holds, exactly once each, wherever it
// gives them up: a by-value `for` releases each element at the end of the turn that
// bound it and the ones a `break` never reached when the loop exits, `clear`
// releases the live length and keeps the buffer, `pop` hands its element to the
// binding, a reassignment releases the old buffer's elements, and a vector in a
// struct's field goes with the struct.
//
// On master none of these ran. The element's `Drop::drop` needs glue over the
// buffer's contents, and `needs_glue` had no arm for a `Vec` — so the buffer went
// back to the allocator with its elements still logically alive, and the whole
// sequence above (`dropD 1` through `dropD 16`, sixteen in all) was missing. The
// counts are as load-bearing as the order: a double release of any one of them
// aborts the run under `MALLOC_CHECK_` set to 3.
//
// `truncate`, `remove` and a `Vec` of a zero-sized type are refused by name
// rather than compiled, so no shape here can silently leak. (`Vec<String>` was
// one of them until its element release landed; `items/vec_of_strings.rs` is that
// container's case and `vec/element_drop_owned_field.rs` the destructor order of an
// element that owns a buffer.)
// ---
struct D(u32);
impl Drop for D {
    fn drop(&mut self) {
        println!("dropD {}", self.0);
    }
}

struct Holder {
    items: Vec<D>,
    tag: u8,
}

fn consumed() {
    let v: Vec<D> = vec![D(1), D(2)];
    for item in v {
        println!("item {}", item.0);
    }
    println!("after consume");
}

fn consumed_early() {
    let v: Vec<D> = vec![D(3), D(4), D(5)];
    for item in v {
        println!("turn {}", item.0);
        if item.0 == 3 {
            break;
        }
    }
    println!("after break");
}

fn into_iter_consumed() {
    let v: Vec<D> = vec![D(6)];
    for item in v.into_iter() {
        println!("next {}", item.0);
    }
    println!("after into_iter");
}

fn cleared() {
    let mut v: Vec<D> = vec![D(7), D(8), D(9)];
    v.clear();
    println!("cleared len {}", v.len());
    v.push(D(10));
    println!("pushed len {}", v.len());
}

fn popped() {
    let mut v: Vec<D> = vec![D(11), D(12)];
    match v.pop() {
        Some(d) => println!("popped {}", d.0),
        None => println!("empty"),
    }
    println!("after pop len {}", v.len());
}

fn reassigned() {
    let mut v: Vec<D> = vec![D(13), D(14)];
    v = Vec::new();
    println!("reassigned len {}", v.len());
}

fn held() {
    let h = Holder { items: vec![D(15), D(16)], tag: 7 };
    println!("held {} {}", h.tag, h.items.len());
}

fn main() {
    consumed();
    consumed_early();
    into_iter_consumed();
    cleared();
    popped();
    reassigned();
    held();
    println!("done");
}
