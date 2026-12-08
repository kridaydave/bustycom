//! The `alloc` and `core` import surface a real crate opens with: `extern crate
//! alloc` and the `alloc::{vec, string, boxed}` paths, the raw allocator
//! (`Layout`, `alloc`, `dealloc`), `core::fmt::{Alignment, Write}` used through a
//! crate's own sink, `core::num::{NonZeroU64, NonZeroUsize}`, `core::ptr::NonNull`,
//! and `core::{usize, isize}` as modules whose `MAX`/`MIN`/`BITS` a program reads.
//!
//! Every value printed is one rustc prints for the same source, so the case fails
//! if an import resolves to a different type or a constant has the wrong width.

extern crate alloc;

use alloc::alloc::{alloc, dealloc, Layout};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Alignment, Write};
use core::isize;
use core::num::{NonZeroU64, NonZeroUsize};
use core::ptr::NonNull;
use core::str::FromStr;
use core::iter::FromIterator;
use core::usize;

struct Sink {
    bytes: u64,
    chars: u64,
}

impl Write for Sink {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes = self.bytes + s.len() as u64;
        fmt::Result::Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        self.chars = self.chars + 1;
        fmt::Result::Ok(())
    }
}

fn main() {
    // `Layout` and the raw allocator: one block, written, read back, released.
    let layout = unsafe { Layout::from_size_align_unchecked(16, 8) };
    println!("layout {} {}", layout.size(), layout.align());
    unsafe {
        let block = alloc(layout);
        *(block as *mut u64) = 42;
        println!("alloc {}", *(block as *const u64));
        dealloc(block, layout);
    }

    // `NonNull` over the pointer the cast produced, copied by value.
    unsafe {
        let block = alloc(layout);
        let pointer: NonNull<u8> = NonNull::new_unchecked(block);
        let copy = pointer;
        println!("nonnull {}", copy.as_ptr() as usize == block as usize);
        dealloc(block, layout);
    }

    // The three collection types imported by their `alloc` paths.
    let boxed: Box<u64> = Box::new(7);
    println!("box {}", *boxed);
    let text: String = String::from("abc");
    println!("string {} {}", text.len(), text.as_str());
    let mut values: Vec<i64> = Vec::new();
    values.push(4);
    println!("vec {}", values[0]);

    // `NonZeroU64` / `NonZeroUsize`: the value, its zeros, and its refusal of 0.
    let nz = unsafe { NonZeroU64::new_unchecked(8) };
    println!("nonzero {} {}", nz.get(), nz.leading_zeros());
    println!("nonzero zero {}", NonZeroU64::new(0).is_none());
    let nzu = unsafe { NonZeroUsize::new_unchecked(3) };
    println!("nonzero usize {} {}", nzu.get(), nzu.trailing_zeros());

    // `Alignment` as an ordinary enum, and a crate's own `Write` sink.
    let align = Alignment::Right;
    let picked = match align {
        Alignment::Left => 1,
        Alignment::Right => 2,
        Alignment::Center => 3,
        _ => 4,
    };
    println!("align {}", picked);
    let mut sink = Sink { bytes: 0, chars: 0 };
    let written_text = sink.write_str("four");
    let written_char = sink.write_char('x');
    println!("sink {} {}", sink.bytes, sink.chars);

    // The primitive modules and their constants.
    println!("usize {} {} {}", usize::MAX, usize::MIN, usize::BITS);
    println!("isize {} {} {}", isize::MAX, isize::MIN, isize::BITS);
}
