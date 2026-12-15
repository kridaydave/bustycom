// A `#[cfg]` block after a kept one contributes nothing, and rustc decides
// "statement or value" by the surviving position: the kept block is the block's
// value. Before this, the dropped statement was still in front of the parser when
// it asked whether it was at the end, so the kept block stayed a statement and the
// body's value was `()`.
fn chosen() -> u32 {
    #[cfg(any())]
    {
        1
    }
    #[cfg(all())]
    {
        2
    }
}

fn nested() -> bool {
    #[cfg(all())]
    {
        #[cfg(all())]
        {
            true
        }
        #[cfg(any())]
        {
            false
        }
    }
}

fn middle_stays_a_statement() -> u32 {
    let mut n = 0u32;
    #[cfg(all())]
    {
        n += 1;
    }
    #[cfg(any())]
    {
        n += 100;
    }
    n += 2;
    n
}

fn real_tail_after_a_dropped_block() -> u32 {
    #[cfg(all())]
    {
        let mut n = 3u32;
        n += 1;
    }
    #[cfg(any())]
    {
        let _ = 0;
    }
    7
}

fn main() {
    println!("{} {} {} {}", chosen(), nested(), middle_stays_a_statement(), real_tail_after_a_dropped_block());
}
