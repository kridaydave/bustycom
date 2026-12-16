// kind = "pass"
// stdout = "NULL\n11 11\n11 22\nERR 22 22\nOK 22 11\nWEAKERR 11 11\n1000 true 22\n"
// exit = 0
// notes = "`AtomicPtr<T>`'s five operations on one slot: a store read back, a swap that returns the previous pointer, a `compare_exchange` that loses and changes nothing, one that wins, a `compare_exchange_weak` that loses, and 1,000 stores through one alias read back through another."
// ---
//
// The pointer family is the one atomic whose payload is an address, so every
// check here is an address read back through the slot rather than a number the
// program also holds — except the deref, which is what proves the address is the
// one that was stored. `ptr::eq` is the comparison rustc compiles a raw pointer
// `==` to, and it is spelled here so the case reads the same in both trees.
//
// The lost `compare_exchange` prints the observed pointer *and* the slot after
// the failure: a failed exchange must leave the cell alone, and a case that
// printed only the returned value would pass on an implementation that stored
// anyway.
use std::ptr;
use std::result::Result;
use std::sync::atomic::{AtomicPtr, Ordering};

fn main() {
    let mut a: u64 = 11;
    let mut b: u64 = 22;
    let pa: *mut u64 = &mut a;
    let pb: *mut u64 = &mut b;

    let slot: AtomicPtr<u64> = AtomicPtr::new(ptr::null_mut());
    match slot.load(Ordering::SeqCst).is_null() {
        true => println!("NULL"),
        false => println!("not-null"),
    }

    slot.store(pa, Ordering::SeqCst);
    let got = slot.load(Ordering::Acquire);
    println!("{} {}", unsafe { *got }, unsafe { *slot.load(Ordering::Relaxed) });

    let old = slot.swap(pb, Ordering::AcqRel);
    println!("{} {}", unsafe { *old }, unsafe { *slot.load(Ordering::SeqCst) });

    match slot.compare_exchange(pa, pa, Ordering::SeqCst, Ordering::SeqCst) {
        Result::Ok(observed) => println!("OK-WRONG {}", unsafe { *observed }),
        Result::Err(observed) => {
            println!("ERR {} {}", unsafe { *observed }, unsafe { *slot.load(Ordering::SeqCst) })
        }
    }

    match slot.compare_exchange(pb, pa, Ordering::SeqCst, Ordering::SeqCst) {
        Result::Ok(observed) => {
            println!("OK {} {}", unsafe { *observed }, unsafe { *slot.load(Ordering::SeqCst) })
        }
        Result::Err(_) => println!("ERR-WRONG"),
    }

    match slot.compare_exchange_weak(pb, pb, Ordering::SeqCst, Ordering::SeqCst) {
        Result::Ok(_) => println!("WEAK-OK-WRONG"),
        Result::Err(observed) => {
            println!("WEAKERR {} {}", unsafe { *observed }, unsafe { *slot.load(Ordering::SeqCst) })
        }
    }

    let first = &slot;
    let second = &slot;
    let mut i = 0;
    let mut same = true;
    while i < 1000 {
        if i % 2 == 0 {
            second.store(pa, Ordering::SeqCst);
        } else {
            second.store(pb, Ordering::SeqCst);
        }
        let seen = first.load(Ordering::SeqCst);
        let want = if i % 2 == 0 { pa } else { pb };
        if !ptr::eq(seen, want) {
            same = false;
        }
        i += 1;
    }
    println!("{} {} {}", i, same, unsafe { *first.load(Ordering::SeqCst) });
}
