/* The runtime leaves `std`'s surface needs and no source body can write:
 * float formatting, `str::replace`, and the checkpoint `catch_unwind` arms.
 *
 * Compiled by the same `cc` the link step already requires and linked into
 * every binary, exactly as `hashmap_runtime.c` is. Everything here is a leaf:
 * the compiler writes the signatures, the shapes and the branches.
 *
 * Floats follow rustc's rule, which is shortest round-trip digits laid out
 * two ways. The digits are the shortest decimal that reads back to the same
 * bits: `snprintf` with `%.*g` at the smallest precision that round-trips
 * through `strtod` (9 digits suffice for an `f32`, 17 for an `f64`, and the
 * values `%.17g` cannot spell — subnormals — are reached by the same search
 * because `strtod` is correctly rounded). `ryu` would find the same digits;
 * the search finds them by asking the library, which is slower per print and
 * correct by construction. `Display` writes those digits as a full decimal
 * with no exponent and no trailing `.0`; `Debug` writes exponent form when
 * the decimal exponent is at least 16 or at most -5 (and the value is not
 * zero), and otherwise the full decimal with `.0` appended when it carries
 * no fraction. `NaN`, `inf` and `-inf` spell themselves in both, and the
 * sign of `-0.0` survives in both.
 *
 * `malloc` failure writes one line to stderr and exits 101, rustc's
 * allocation-failure status, as the map runtime does.
 */

#include <math.h>
#include <setjmp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void busty_std_oom(void) {
    static const char message[] = "memory allocation failed\n";
    if (write(2, message, sizeof message - 1) < 0) {
        /* the exit below is the diagnostic that matters */
    }
    exit(101);
}

static void *busty_std_alloc(size_t bytes) {
    void *p = malloc(bytes == 0 ? 1 : bytes);
    if (p == NULL) {
        busty_std_oom();
    }
    return p;
}

/* ------------------------------------------------------------------ floats */

/* The shortest digit string that round-trips, as `digits` (no sign, no dot)
 * and `exp10`, the decimal exponent of the first digit: value is
 * digits[0].digits[1..] * 10^exp10. A shortest `1e20` is digits "1" with
 * exp10 20. Zero answers digits "0", exp10 0. */
static void busty_shortest_digits(double value, int is_f32, char *digits, int *ndigits, int *exp10) {
    char buf[64];
    int prec_max = is_f32 ? 9 : 17;
    for (int prec = 1; prec <= prec_max; prec++) {
        snprintf(buf, sizeof buf, "%.*g", prec, value);
        char *end = NULL;
        double back = strtod(buf, &end);
        int same;
        if (is_f32) {
            float a = (float)value;
            float b = (float)back;
            uint32_t ua, ub;
            memcpy(&ua, &a, sizeof ua);
            memcpy(&ub, &b, sizeof ub);
            same = ua == ub;
        } else {
            uint64_t ua, ub;
            memcpy(&ua, &value, sizeof ua);
            memcpy(&ub, &back, sizeof ub);
            same = ua == ub;
        }
        if (same) {
            break;
        }
    }
    /* `buf` is `%g` output: digits, an optional dot, an optional exponent. */
    int n = 0;
    int exp = 0;
    int seen_dot = 0;
    int frac_digits = 0;
    for (char *p = buf; *p != '\0'; p++) {
        if (*p == '-') {
            continue;
        }
        if (*p == 'e') {
            exp = atoi(p + 1);
            break;
        }
        if (*p == '.') {
            seen_dot = 1;
            continue;
        }
        digits[n++] = *p;
        if (seen_dot) {
            frac_digits++;
        }
    }
    /* value = digits * 10^(exp - frac_digits); the first digit sits at
     * exp10 = exp + (position of the point)... normalise: strip leading
     * zeros (only `0` itself has any), then the first digit's place is
     * (n - 1 + exp - frac_digits). */
    while (n > 1 && digits[0] == '0') {
        memmove(digits, digits + 1, (size_t)(n - 1));
        n--;
    }
    while (n > 1 && digits[n - 1] == '0') {
        n--;
    }
    *ndigits = n;
    *exp10 = (n - 1) + exp - frac_digits;
    digits[n] = '\0';
}

/* Write the digits as a full decimal: `digits`, the point `exp10 + 1` places
 * from the left. `debug` appends `.0` when there is no fraction. Returns the
 * length written. */
static size_t busty_write_plain(const char *digits, int ndigits, int exp10, int debug, char *out) {
    size_t at = 0;
    int point = exp10 + 1; /* digits before the point; may be <= 0 or > ndigits */
    if (point <= 0) {
        out[at++] = '0';
        out[at++] = '.';
        for (int i = 0; i < -point; i++) {
            out[at++] = '0';
        }
        for (int i = 0; i < ndigits; i++) {
            out[at++] = digits[i];
        }
    } else if (point >= ndigits) {
        for (int i = 0; i < ndigits; i++) {
            out[at++] = digits[i];
        }
        for (int i = ndigits; i < point; i++) {
            out[at++] = '0';
        }
        if (debug) {
            out[at++] = '.';
            out[at++] = '0';
        }
    } else {
        for (int i = 0; i < point; i++) {
            out[at++] = digits[i];
        }
        out[at++] = '.';
        for (int i = point; i < ndigits; i++) {
            out[at++] = digits[i];
        }
    }
    return at;
}

/* Write a finite non-zero magnitude `value` (already absolute) in Debug's
 * shape: exponent form when exp10 >= 16 or exp10 <= -5. */
static size_t busty_write_debug(double value, int is_f32, char *out) {
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits(value, is_f32, digits, &ndigits, &exp10);
    if (exp10 >= 16 || exp10 <= -5) {
        size_t at = 0;
        out[at++] = digits[0];
        if (ndigits > 1) {
            out[at++] = '.';
            for (int i = 1; i < ndigits; i++) {
                out[at++] = digits[i];
            }
        }
        out[at++] = 'e';
        at += (size_t)snprintf(out + at, 16, "%d", exp10);
        return at;
    }
    return busty_write_plain(digits, ndigits, exp10, 1, out);
}

/* The buffer `sprintf`-style writers below fill: a plain decimal of the
 * largest finite double is 309 digits plus a sign and a point; 400 covers
 * every spelling both shapes take. */
#define BUSTY_FLOAT_BUF 400

/* `f64` Display: the digits written plain, never an exponent. */
size_t busty_fmt_f64(const double *value, char *out) {
    double v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    double mag = signbit(v) ? -v : v;
    if (mag == 0.0) {
        out[at++] = '0';
        return at;
    }
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits(mag, 0, digits, &ndigits, &exp10);
    return at + busty_write_plain(digits, ndigits, exp10, 0, out + at);
}

/* `f64` Debug. */
size_t busty_fmt_f64_debug(const double *value, char *out) {
    double v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    double mag = signbit(v) ? -v : v;
    if (mag == 0.0) {
        out[at++] = '0';
        out[at++] = '.';
        out[at++] = '0';
        return at;
    }
    return at + busty_write_debug(mag, 0, out + at);
}

/* `f32` Display: shortest digits that round-trip as an `f32`, laid plain. */
size_t busty_fmt_f32(const float *value, char *out) {
    float v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    float mag = signbit(v) ? -v : v;
    if (mag == 0.0f) {
        out[at++] = '0';
        return at;
    }
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits((double)mag, 1, digits, &ndigits, &exp10);
    return at + busty_write_plain(digits, ndigits, exp10, 0, out + at);
}

/* `f32` Debug. */
size_t busty_fmt_f32_debug(const float *value, char *out) {
    float v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    float mag = signbit(v) ? -v : v;
    if (mag == 0.0f) {
        out[at++] = '0';
        out[at++] = '.';
        out[at++] = '0';
        return at;
    }
    return at + busty_write_debug((double)mag, 1, out + at);
}

/* ------------------------------------------------------------- `str::replace` */

/* A `String`'s three words, laid exactly as the compiler lays them. */
typedef struct {
    const char *data;
    size_t len;
    size_t cap;
} busty_str_words;

/* `text` with every non-overlapping occurrence of `from` replaced by `to`,
 * scanning left to right and never rescanning what was written — rustc's
 * `str::replace`. An empty `from` matches at every position and at the end,
 * which is rustc's empty-pattern rule. The result is a fresh buffer (or NULL
 * for an empty result, which is a `String`'s empty state); `out` receives its
 * length and capacity, the capacity being the length, as `String::from`
 * leaves it.
 *
 * `text` and `to` may alias `from`'s storage through the caller's buffer:
 * the answer is built in its own block and the inputs are read to the end
 * before anything is freed, which is the caller's job. */
const char *busty_str_replace(
    const char *text,
    size_t text_len,
    const char *from,
    size_t from_len,
    const char *to,
    size_t to_len,
    size_t *out_len,
    size_t *out_cap
) {
    size_t count = 0;
    if (from_len == 0) {
        count = text_len + 1;
    } else if (from_len <= text_len) {
        size_t at = 0;
        while (at + from_len <= text_len) {
            if (memcmp(text + at, from, from_len) == 0) {
                count++;
                at += from_len;
            } else {
                at++;
            }
        }
    }
    size_t total = text_len + count * to_len - count * from_len;
    if (total == 0) {
        *out_len = 0;
        *out_cap = 0;
        return NULL;
    }
    char *out = (char *)busty_std_alloc(total);
    size_t written = 0;
    if (from_len == 0) {
        for (size_t i = 0; i <= text_len; i++) {
            memcpy(out + written, to, to_len);
            written += to_len;
            if (i < text_len) {
                out[written++] = text[i];
            }
        }
    } else {
        size_t at = 0;
        while (at < text_len) {
            if (at + from_len <= text_len && memcmp(text + at, from, from_len) == 0) {
                memcpy(out + written, to, to_len);
                written += to_len;
                at += from_len;
            } else {
                out[written++] = text[at++];
            }
        }
    }
    *out_len = written;
    *out_cap = written;
    return out;
}

/* `str::trim`: the trimmed text's data and length — a view into the input,
 * nothing copied. *out_len receives the length. The whitespace set is ASCII
 * (space, tab, newline, carriage return, vertical tab, form feed), which is
 * what rustc's `trim` strips for the ASCII inputs this build writes; full
 * Unicode whitespace needs decoding the runtime does not do. */
const char *busty_str_trim(
    const char *text,
    size_t text_len,
    size_t *out_len,
    size_t unused
) {
    (void)unused;
    size_t lo = 0;
    size_t hi = text_len;
    while (lo < hi) {
        char c = text[lo];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
            lo++;
        } else {
            break;
        }
    }
    while (hi > lo) {
        char c = text[hi - 1];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
            hi--;
        } else {
            break;
        }
    }
    *out_len = hi - lo;
    return text + lo;
}

/* `str::starts_with` (kind 0), `ends_with` (1), `contains` (2): 1 when the
 * byte-wise test holds, 0 otherwise. An empty pattern is a prefix and a
 * suffix and is contained everywhere, as rustc's are. */
int busty_str_test(
    const char *text,
    size_t text_len,
    const char *pat,
    size_t pat_len,
    long kind
) {
    if (pat_len == 0) {
        return 1;
    }
    if (pat_len > text_len) {
        return 0;
    }
    if (kind == 0) {
        return memcmp(text, pat, pat_len) == 0;
    }
    if (kind == 1) {
        return memcmp(text + text_len - pat_len, pat, pat_len) == 0;
    }
    for (size_t at = 0; at + pat_len <= text_len; at++) {
        if (memcmp(text + at, pat, pat_len) == 0) {
            return 1;
        }
    }
    return 0;
}

/* ----------------------------------------------------------------- catch_unwind */

/* The checkpoint record `catch_unwind` arms. It is one of the unwind chain's
 * records, laid out as the walker expects: `next` is the previous record and
 * `cleanup` is the function the walker reaches through it — but a catch
 * record's cleanup is `__busty_catch_cleanup` (below), which longjmps back
 * to the guarded call instead of running glue, because the frames between
 * the panic and the catch already ran their own cleanup on the way in.
 * `armed` is 1 while the call is guarded and cleared (`busty_catch_disarm`)
 * before the record is popped; the cleanup checks it and only longjmps
 * while armed. `env` is a `jmp_buf` — 200 bytes on glibc x86-64 — and
 * codegen allocates the record at the width its own target's `setjmp`
 * needs: 24 bytes of header plus the buffer.
 *
 * `busty_catch_disarm` is codegen's own emitted sequence (clear `armed`,
 * restore `@busty_unwind_top`, free the record) rather than a call here:
 * inlining it keeps `@busty_unwind_top` and `malloc` out of this file's
 * symbol surface. This file owns only the two libc calls. */
typedef struct busty_catch {
    void *next;
    void *cleanup;
    volatile int armed;
    jmp_buf env;
} busty_catch;

/* The longjmp half of the checkpoint. The `setjmp` half is *inline at the
 * call site codegen emits* (`declare i32 @_setjmp(ptr)` in the guarded
 * function's own frame), never a wrapped call: glibc's `_setjmp` saves the
 * caller's callee-saved registers and return address *as `_setjmp`'s own
 * frame sees them* — one frame deeper than its caller — so a wrapper that
 * calls `_setjmp` and returns saves a frame that has already been popped by
 * the time a longjmp resumes into it. Measured on glibc 2.39 x86-64: a
 * `noinline` wrapper resumed with the value the caller spilled before the
 * call, not the longjmp's, every time. Calling `_setjmp` directly in the
 * guarded function is the only form whose saved frame is the function's. */
__attribute__((noreturn)) void busty_catch_longjmp(busty_catch *record) {
    longjmp(record->env, 1);
    __builtin_unreachable();
}

/* ------------------------------------------------------------------- BTreeMap */

/* A `BTreeMap`, as a sorted array: `kind` is the key's scalar width in bytes
 * (`BTreeMap` over a `bool`/`char`/integer key) or 0 for a `&str` key, whose
 * content orders it. Ordering is `memcmp` over the key bytes for a scalar
 * width — little-endian signed integers do not order by their bytes, so a
 * signed key's width carries a sign flag in its top bit, set by the compiler
 * (`kind` is width, or width | 0x80 for a signed key), and the comparison
 * flips the sign bit of the first byte before comparing, which is the byte
 * order of a two's-complement value read big-endian. A `&str` orders by its
 * bytes, then by length, which is rustc's `str` order. */
typedef struct {
    size_t len;
    size_t cap;
    size_t ksize;
    size_t vsize;
    size_t kind;
    unsigned char *keys;
    unsigned char *vals;
} busty_btree;

static int busty_btree_cmp_scalar(const unsigned char *a, const unsigned char *b, size_t width, int is_signed) {
    if (!is_signed) {
        return memcmp(a, b, width);
    }
    for (size_t i = width; i-- > 0;) {
        unsigned char ua = a[i];
        unsigned char ub = b[i];
        if (i == width - 1) {
            ua = (unsigned char)(ua ^ 0x80u);
            ub = (unsigned char)(ub ^ 0x80u);
        }
        if (ua != ub) {
            return ua < ub ? -1 : 1;
        }
    }
    return 0;
}

static int busty_btree_cmp(const busty_btree *m, const unsigned char *a, const unsigned char *b) {
    if (m->kind == 0) {
        const char *pa = NULL;
        const char *pb = NULL;
        size_t la = 0;
        size_t lb = 0;
        memcpy(&pa, a, sizeof pa);
        memcpy(&la, (const unsigned char *)a + sizeof pa, sizeof la);
        memcpy(&pb, b, sizeof pb);
        memcpy(&lb, (const unsigned char *)b + sizeof pb, sizeof lb);
        size_t n = la < lb ? la : lb;
        int c = n == 0 ? 0 : memcmp(pa, pb, n);
        if (c != 0) {
            return c;
        }
        if (la != lb) {
            return la < lb ? -1 : 1;
        }
        return 0;
    }
    size_t width = m->kind & 0x7fu;
    int is_signed = (m->kind & 0x80u) != 0;
    return busty_btree_cmp_scalar(a, b, width, is_signed);
}

/* The index of `key`, or of the slot it belongs at, in `*found`. */
static size_t busty_btree_at(const busty_btree *m, const void *key, int *found) {
    size_t lo = 0;
    size_t hi = m->len;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        int c = busty_btree_cmp(m, m->keys + mid * m->ksize, (const unsigned char *)key);
        if (c == 0) {
            *found = 1;
            return mid;
        }
        if (c < 0) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    *found = 0;
    return lo;
}

void *busty_btree_new(size_t ksize, size_t vsize, size_t kind) {
    busty_btree *m = (busty_btree *)busty_std_alloc(sizeof(busty_btree));
    m->len = 0;
    m->cap = 0;
    m->ksize = ksize;
    m->vsize = vsize;
    m->kind = kind;
    m->keys = NULL;
    m->vals = NULL;
    return m;
}

size_t busty_btree_len(void *mp) {
    const busty_btree *m = (const busty_btree *)mp;
    return m == NULL ? 0 : m->len;
}

void busty_btree_free(void *mp) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return;
    }
    free(m->keys);
    free(m->vals);
    free(m);
}

static void busty_btree_grow(busty_btree *m, size_t need) {
    if (need <= m->cap) {
        return;
    }
    size_t cap = m->cap == 0 ? 8 : m->cap;
    while (cap < need) {
        cap *= 2;
    }
    m->keys = (unsigned char *)realloc(m->keys, cap * m->ksize);
    if (m->keys == NULL) {
        busty_std_oom();
    }
    m->vals = (unsigned char *)realloc(m->vals, cap * m->vsize);
    if (m->vals == NULL) {
        busty_std_oom();
    }
    m->cap = cap;
}

/* `insert`: 1 and the replaced value written to `old` when the key was
 * present, 0 otherwise. */
int busty_btree_insert(void *mp, const void *key, const void *value, void *old) {
    busty_btree *m = (busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (found) {
        if (old != NULL) {
            memcpy(old, m->vals + at * m->vsize, m->vsize);
        }
        memcpy(m->vals + at * m->vsize, value, m->vsize);
        return 1;
    }
    busty_btree_grow(m, m->len + 1);
    memmove(m->keys + (at + 1) * m->ksize, m->keys + at * m->ksize, (m->len - at) * m->ksize);
    memmove(m->vals + (at + 1) * m->vsize, m->vals + at * m->vsize, (m->len - at) * m->vsize);
    memcpy(m->keys + at * m->ksize, key, m->ksize);
    memcpy(m->vals + at * m->vsize, value, m->vsize);
    m->len++;
    return 0;
}

/* The value's address for `key`, or NULL. */
void *busty_btree_get(void *mp, const void *key) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return NULL;
    }
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    return found ? (void *)(m->vals + at * m->vsize) : NULL;
}

int busty_btree_contains(void *mp, const void *key) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return 0;
    }
    int found = 0;
    (void)busty_btree_at(m, key, &found);
    return found;
}

/* `remove`: 1 and the taken value written to `old` when present. */
int busty_btree_remove(void *mp, const void *key, void *old) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return 0;
    }
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (!found) {
        return 0;
    }
    if (old != NULL) {
        memcpy(old, m->vals + at * m->vsize, m->vsize);
    }
    memmove(m->keys + at * m->ksize, m->keys + (at + 1) * m->ksize, (m->len - at - 1) * m->ksize);
    memmove(m->vals + at * m->vsize, m->vals + (at + 1) * m->vsize, (m->len - at - 1) * m->vsize);
    m->len--;
    return 1;
}

/* The key's and value's addresses at the `i`th entry in key order. The map
 * only grows by insert, so an index a caller holds between calls is stable
 * unless it inserts or removes — the same contract the hash table's slot
 * index carries. `i` at or past the length answers NULL. */
void *busty_btree_key_at(void *mp, size_t i) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return NULL;
    }
    return (void *)(m->keys + i * m->ksize);
}

void *busty_btree_val_at(void *mp, size_t i) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return NULL;
    }
    return (void *)(m->vals + i * m->vsize);
}
