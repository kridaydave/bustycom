// A method's receiver that names a binding the enclosing closure captured was
// built as a frame slot of the closure's own body, and nothing ever stores into
// that slot: a captured name lives in the closure's environment. The read
// answered whatever the frame happened to hold, so `n.wrapping_add(*x)` over a
// captured `n` printed `851` where rustc prints `16` — compiling, running,
// exiting 0, and printing a number nothing in the tree compared.
//
// The contrast is the diagnosis, and it is why the operator spellings are here
// beside every method: `n += *x` and `n = n + *x` on the *same* captured local
// were right, because an operator's read goes through `read_of_local`, which
// resolves the capture to its environment field. Two spellings of one local
// disagreed about where the local lives and only one of them was right. A fix
// that made the method agree by moving the operator instead would trade one
// wrong number for another, so each operator row sits under the same closure
// that carries its method.
//
// Captured is not one shape: a `move` closure owns the local in its
// environment, a local that is not captured is a frame slot the read must keep
// reading as a frame slot, and a closure nested inside the closure that
// captured reaches the local through two environments.
fn main() {
    // A closure that borrows the local it mutates.
    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n = n.wrapping_add(*x);
    });
    println!("wrapping_add {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n = n.wrapping_sub(*x);
    });
    println!("wrapping_sub {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n = n.wrapping_mul(*x);
    });
    println!("wrapping_mul {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n = n.checked_add(*x).unwrap();
    });
    println!("checked_add {}", n);

    // At its own width: `saturating_add` on a `u8` must stop at the ceiling the
    // receiver's type sets, not the destination's.
    let mut n: u8 = 250;
    let v: Vec<u8> = vec![5, 5, 5];
    v.iter().for_each(|x| {
        n = n.saturating_add(*x);
    });
    println!("saturating_add {}", n);

    let mut n: u64 = 2;
    let v: Vec<u32> = vec![2, 2];
    v.iter().for_each(|x| {
        n = n.pow(*x);
    });
    println!("pow {}", n);

    // The operator spellings beside them, on the same captured local.
    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n += *x;
    });
    println!("add_assign {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n -= *x;
    });
    println!("sub_assign {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n *= *x;
    });
    println!("mul_assign {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        n = n + *x;
    });
    println!("add_value {}", n);

    // A `move` closure owns the local it mutates, so the read is out of the
    // environment this body was handed rather than one it borrowed through.
    let mut n: u64 = 10;
    let mut f = move |x: u64| -> u64 {
        n = n.wrapping_add(x);
        n
    };
    let a = f(1);
    let b = f(2);
    let c = f(3);
    println!("move_wrapping_add {} {} {}", a, b, c);

    let mut n: u8 = 250;
    let mut f = move |x: u8| -> u8 {
        n = n.saturating_add(x);
        n
    };
    let a = f(5);
    let b = f(5);
    println!("move_saturating_add {} {}", a, b);

    let mut n: u64 = 10;
    let mut f = move |x: u64| -> u64 {
        n += x;
        n
    };
    let a = f(1);
    let b = f(2);
    println!("move_add_assign {} {}", a, b);

    // A local nothing captures: the read must stay the frame slot it always was.
    let mut n: u64 = 10;
    n = n.wrapping_add(3);
    n = n.wrapping_mul(2);
    println!("plain_local {}", n);

    // Two environments deep: the inner closure captures the outer closure's
    // capture, and the method is on the name it reached through both.
    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        let mut step = |y: u64| {
            n = n.wrapping_add(y);
        };
        step(*x);
    });
    println!("nested_method {}", n);

    let mut n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        let mut step = |y: u64| {
            n += y;
        };
        step(*x);
    });
    println!("nested_operator {}", n);

    // A nested closure that only reads, beside the binding it left alone.
    let n: u64 = 10;
    let v: Vec<u64> = vec![1, 2, 3];
    v.iter().for_each(|x| {
        let step = |y: u64| -> u64 { n.wrapping_add(y) };
        let r = step(*x);
        println!("nested_read {}", r);
    });
    println!("nested_read_base {}", n);
}
