// kind = "pass"
// stdout = "8 16 0\nfree dial 9\nfree gauge 4\ndone\n"
// exit = 0
//
// A hand-written vtable whose `object_drop` field is a generic function's
// instantiation (`object_drop::<Dial>`), built in a struct literal the way
// `anyhow` builds its own table. Three failures are visible in the stream:
//
//   - a path with a turbofish and no call is what this row stopped refusing, so
//     the build reaching `main` at all is half of what it pins;
//   - the widths come from `size_of::<E>()` inside each instantiation, so one
//     address standing for every instantiation cannot print `8 16 0` — it could
//     only print one number three times, or fail to link;
//   - each concrete `Drop` prints its own payload (`free dial 9`, `free gauge 4`),
//     so a table that named the wrong type's dropper prints the wrong value, and a
//     release that ran twice prints a line twice or frees a block twice.
//
// `Marker` has no bytes, so its box holds the alignment word rather than a block:
// the zero-sized payload in the same table is the release that must be nothing at
// all. Verified under valgrind's full leak check against the build that passes it:
// 11 allocs, 11 frees, 0 errors. The same program under rustc prints these bytes
// and exits 0.
// ---
use std::mem::size_of;
use std::ptr::NonNull;

struct Slot<E> {
    value: E,
}

#[repr(transparent)]
struct Own {
    ptr: NonNull<Slot<()>>,
}

impl Copy for Own {}

impl Clone for Own {
    fn clone(&self) -> Self {
        *self
    }
}

struct VTable {
    object_drop: unsafe fn(Own),
    width: unsafe fn(Own) -> i64,
}

trait Released {
    unsafe fn release(own: Own);
}

struct Dial {
    degrees: i64,
}

struct Gauge {
    reading: i64,
    scale: i64,
}

struct Marker;

impl Released for Dial {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.as_ptr().cast::<Slot<Dial>>());
    }
}

impl Released for Gauge {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.as_ptr().cast::<Slot<Gauge>>());
    }
}

impl Released for Marker {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.as_ptr().cast::<Slot<Marker>>());
    }
}

impl Drop for Dial {
    fn drop(&mut self) {
        println!("free dial {}", self.degrees);
    }
}

impl Drop for Gauge {
    fn drop(&mut self) {
        println!("free gauge {}", self.reading);
    }
}

unsafe fn object_drop<E: Released>(own: Own) {
    E::release(own);
}

unsafe fn width_of<E>(own: Own) -> i64 {
    let _ = own;
    size_of::<E>() as i64
}

fn main() {
    let dial = &VTable { object_drop: object_drop::<Dial>, width: width_of::<Dial> };
    let gauge = &VTable { object_drop: object_drop::<Gauge>, width: width_of::<Gauge> };
    let marker = &VTable { object_drop: object_drop::<Marker>, width: width_of::<Marker> };
    let a: Box<Slot<Dial>> = Box::new(Slot { value: Dial { degrees: 9 } });
    let b: Box<Slot<Gauge>> = Box::new(Slot { value: Gauge { reading: 4, scale: 2 } });
    let c: Box<Slot<Marker>> = Box::new(Slot { value: Marker });
    let own_a = Own { ptr: NonNull::new(Box::into_raw(a).cast::<Slot<()>>()).unwrap() };
    let own_b = Own { ptr: NonNull::new(Box::into_raw(b).cast::<Slot<()>>()).unwrap() };
    let own_c = Own { ptr: NonNull::new(Box::into_raw(c).cast::<Slot<()>>()).unwrap() };
    let widths = unsafe { ((dial.width)(own_a), (gauge.width)(own_b), (marker.width)(own_c)) };
    println!("{} {} {}", widths.0, widths.1, widths.2);
    unsafe { (dial.object_drop)(own_a) };
    unsafe { (gauge.object_drop)(own_b) };
    unsafe { (marker.object_drop)(own_c) };
    println!("done");
}
