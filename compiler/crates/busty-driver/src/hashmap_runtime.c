/* The table `std::collections::HashMap` is built on, as a runtime.
 *
 * The compiler writes the map's type, its method signatures and its bounds; this
 * file writes the table. It is compiled by the same `cc` the link step already
 * requires, and linked into every binary — a library crate that uses a map
 * archives calls to these functions, and the link that produces the executable is
 * the last place they can be resolved.
 *
 * The table is open addressing with linear probing: `cap` slots, a byte of state
 * per slot (0 empty, 1 full, 2 tombstone), keys in an array of `ksize` bytes per
 * slot and values in an array of `vsize`. `cap` is a power of two and a slot's
 * home is `hash & (cap - 1)`. The load factor is 3/4 of `cap` counting
 * tombstones, so a run of removals cannot make a probe sequence unbounded without
 * a rehash.
 *
 * The hash is FNV-1a, 64-bit, over the key's bytes as this build lays them out:
 * `kind` is the width of a scalar key in bytes (1, 2, 4 or 8) or 0 for a `&str`,
 * whose bytes are the string's own — a `&str` here is a pointer and a length, and
 * hashing the pair would hash an address. Equality is `memcmp` of that same
 * width, or a length and `memcmp` for a `&str`. Nothing here reads padding: a
 * scalar's width is its size and a string's bytes are its content.
 *
 * `malloc`, `realloc` and `free` are the allocator. A table that cannot grow
 * writes one line to stderr and exits 101, which is the status rustc's own
 * allocation failure ends at.
 */

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef struct {
    size_t cap;
    size_t len;
    size_t used; /* live entries plus tombstones: what the load factor counts */
    size_t ksize;
    size_t vsize;
    size_t kind;
    unsigned char *states;
    unsigned char *keys;
    unsigned char *vals;
} busty_map;

#define BUSTY_MAP_EMPTY 0
#define BUSTY_MAP_FULL 1
#define BUSTY_MAP_TOMB 2
#define BUSTY_MAP_NONE ((size_t)-1)
#define BUSTY_FNV_OFFSET 0xcbf29ce484222325ULL
#define BUSTY_FNV_PRIME 0x100000001b3ULL

static void busty_map_oom(void) {
    static const char message[] = "memory allocation of a map failed\n";
    if (write(2, message, sizeof message - 1) < 0) {
        /* the exit below is the diagnostic that matters */
    }
    exit(101);
}

static void *busty_map_alloc(size_t bytes) {
    void *p = malloc(bytes == 0 ? 1 : bytes);
    if (p == NULL) {
        busty_map_oom();
    }
    return p;
}

static uint64_t busty_map_bytes(uint64_t hash, const unsigned char *bytes, size_t len) {
    size_t i = 0;
    while (i < len) {
        hash ^= (uint64_t)bytes[i];
        hash *= BUSTY_FNV_PRIME;
        i = i + 1;
    }
    return hash;
}

/* A `&str` is a pointer and a length; the pair is what the slot holds. */
static uint64_t busty_map_str_hash(uint64_t hash, const unsigned char *slot) {
    const unsigned char *bytes = NULL;
    size_t len = 0;
    memcpy(&bytes, slot, sizeof bytes);
    memcpy(&len, slot + sizeof bytes, sizeof len);
    if (bytes == NULL || len == 0) {
        return hash;
    }
    return busty_map_bytes(hash, bytes, len);
}

static uint64_t busty_map_hash(const busty_map *m, const void *key) {
    if (m->kind == 0) {
        return busty_map_str_hash(BUSTY_FNV_OFFSET, (const unsigned char *)key);
    }
    return busty_map_bytes(BUSTY_FNV_OFFSET, (const unsigned char *)key, m->kind);
}

static int busty_map_eq(const busty_map *m, const void *a, const void *b) {
    if (m->kind == 0) {
        const unsigned char *pa = NULL;
        const unsigned char *pb = NULL;
        size_t la = 0;
        size_t lb = 0;
        memcpy(&pa, a, sizeof pa);
        memcpy(&la, (const unsigned char *)a + sizeof pa, sizeof la);
        memcpy(&pb, b, sizeof pb);
        memcpy(&lb, (const unsigned char *)b + sizeof pb, sizeof lb);
        if (la != lb) {
            return 0;
        }
        if (la == 0) {
            return 1;
        }
        return memcmp(pa, pb, la) == 0;
    }
    return memcmp(a, b, m->kind) == 0;
}

static void busty_map_rehash(busty_map *m, size_t cap) {
    unsigned char *states = (unsigned char *)busty_map_alloc(cap);
    memset(states, BUSTY_MAP_EMPTY, cap);
    unsigned char *keys = (unsigned char *)busty_map_alloc(cap * m->ksize);
    unsigned char *vals = (unsigned char *)busty_map_alloc(cap * m->vsize);
    size_t mask = cap - 1;
    size_t index = 0;
    while (index < m->cap) {
        if (m->states[index] == BUSTY_MAP_FULL) {
            const unsigned char *key = m->keys + index * m->ksize;
            size_t slot = (size_t)busty_map_hash(m, key) & mask;
            while (states[slot] == BUSTY_MAP_FULL) {
                slot = (slot + 1) & mask;
            }
            states[slot] = BUSTY_MAP_FULL;
            memcpy(keys + slot * m->ksize, key, m->ksize);
            memcpy(vals + slot * m->vsize, m->vals + index * m->vsize, m->vsize);
        }
        index = index + 1;
    }
    free(m->states);
    free(m->keys);
    free(m->vals);
    m->states = states;
    m->keys = keys;
    m->vals = vals;
    m->cap = cap;
    m->used = m->len;
}

/* Room for one more entry, doubling when three quarters of the table is used. */
static void busty_map_reserve(busty_map *m) {
    if (m->cap == 0) {
        busty_map_rehash(m, 8);
        return;
    }
    if ((m->used + 1) * 4 > m->cap * 3) {
        busty_map_rehash(m, m->cap * 2);
    }
}

void *busty_map_new(size_t ksize, size_t vsize, size_t kind) {
    busty_map *m = (busty_map *)busty_map_alloc(sizeof(busty_map));
    m->cap = 0;
    m->len = 0;
    m->used = 0;
    m->ksize = ksize;
    m->vsize = vsize;
    m->kind = kind;
    m->states = NULL;
    m->keys = NULL;
    m->vals = NULL;
    return m;
}

size_t busty_map_len(void *mp) {
    const busty_map *m = (const busty_map *)mp;
    if (m == NULL) {
        return 0;
    }
    return m->len;
}

size_t busty_map_capacity(void *mp) {
    const busty_map *m = (const busty_map *)mp;
    if (m == NULL) {
        return 0;
    }
    return m->cap;
}

/* The slot holding `key`, or BUSTY_MAP_NONE. */
static size_t busty_map_find(const busty_map *m, const void *key) {
    if (m == NULL || m->cap == 0) {
        return BUSTY_MAP_NONE;
    }
    size_t mask = m->cap - 1;
    size_t slot = (size_t)busty_map_hash(m, key) & mask;
    size_t seen = 0;
    while (seen < m->cap) {
        if (m->states[slot] == BUSTY_MAP_EMPTY) {
            return BUSTY_MAP_NONE;
        }
        if (m->states[slot] == BUSTY_MAP_FULL && busty_map_eq(m, m->keys + slot * m->ksize, key)) {
            return slot;
        }
        slot = (slot + 1) & mask;
        seen = seen + 1;
    }
    return BUSTY_MAP_NONE;
}

/* The slot `key` lives in or would be written to. `found` is 1 when the slot
 * already holds `key`. A table that would have to grow to hold a new key grows
 * here, so the slot this answers stays the slot an insert uses. */
size_t busty_map_probe(void *mp, const void *key, size_t *found) {
    busty_map *m = (busty_map *)mp;
    size_t slot = busty_map_find(m, key);
    if (slot != BUSTY_MAP_NONE) {
        if (found != NULL) {
            *found = 1;
        }
        return slot;
    }
    if (found != NULL) {
        *found = 0;
    }
    busty_map_reserve(m);
    size_t mask = m->cap - 1;
    size_t home = (size_t)busty_map_hash(m, key) & mask;
    slot = home;
    size_t first_tomb = BUSTY_MAP_NONE;
    while (1) {
        if (m->states[slot] == BUSTY_MAP_EMPTY) {
            return first_tomb == BUSTY_MAP_NONE ? slot : first_tomb;
        }
        if (m->states[slot] == BUSTY_MAP_TOMB && first_tomb == BUSTY_MAP_NONE) {
            first_tomb = slot;
        }
        slot = (slot + 1) & mask;
    }
}

/* Write `key` and `value` into `slot`, which `busty_map_probe` chose. */
void busty_map_put_at(void *mp, size_t slot, const void *key, const void *value) {
    busty_map *m = (busty_map *)mp;
    if (m->states[slot] != BUSTY_MAP_FULL) {
        m->len = m->len + 1;
        if (m->states[slot] != BUSTY_MAP_TOMB) {
            m->used = m->used + 1;
        }
    }
    m->states[slot] = BUSTY_MAP_FULL;
    memcpy(m->keys + slot * m->ksize, key, m->ksize);
    memcpy(m->vals + slot * m->vsize, value, m->vsize);
}

void *busty_map_key_at(void *mp, size_t slot) {
    busty_map *m = (busty_map *)mp;
    return m->keys + slot * m->ksize;
}

void *busty_map_val_at(void *mp, size_t slot) {
    busty_map *m = (busty_map *)mp;
    return m->vals + slot * m->vsize;
}

/* The first full slot at or after `from`, or BUSTY_MAP_NONE. */
size_t busty_map_next(void *mp, size_t from) {
    const busty_map *m = (const busty_map *)mp;
    if (m == NULL) {
        return BUSTY_MAP_NONE;
    }
    size_t slot = from;
    while (slot < m->cap) {
        if (m->states[slot] == BUSTY_MAP_FULL) {
            return slot;
        }
        slot = slot + 1;
    }
    return BUSTY_MAP_NONE;
}

/* `insert`: 1 and the replaced value written to `old` when the key was present,
 * 0 when it was new. */
int busty_map_insert(void *mp, const void *key, const void *value, void *old) {
    busty_map *m = (busty_map *)mp;
    size_t slot = busty_map_find(m, key);
    if (slot != BUSTY_MAP_NONE) {
        if (old != NULL) {
            memcpy(old, m->vals + slot * m->vsize, m->vsize);
        }
        memcpy(m->vals + slot * m->vsize, value, m->vsize);
        return 1;
    }
    size_t found = 0;
    slot = busty_map_probe(m, key, &found);
    busty_map_put_at(m, slot, key, value);
    return 0;
}

/* `get`: the address of the stored value, or NULL. */
void *busty_map_get(void *mp, const void *key) {
    const busty_map *m = (const busty_map *)mp;
    size_t slot = busty_map_find(m, key);
    if (slot == BUSTY_MAP_NONE) {
        return NULL;
    }
    return m->vals + slot * m->vsize;
}

int busty_map_contains(void *mp, const void *key) {
    const busty_map *m = (const busty_map *)mp;
    return busty_map_find(m, key) == BUSTY_MAP_NONE ? 0 : 1;
}

/* `remove`: 1 and the removed value written to `out` when the key was present.
 * The slot becomes a tombstone, so a probe that passes over it keeps searching
 * and a later insert may reuse it. */
int busty_map_remove(void *mp, const void *key, void *out) {
    busty_map *m = (busty_map *)mp;
    size_t slot = busty_map_find(m, key);
    if (slot == BUSTY_MAP_NONE) {
        return 0;
    }
    if (out != NULL) {
        memcpy(out, m->vals + slot * m->vsize, m->vsize);
    }
    m->states[slot] = BUSTY_MAP_TOMB;
    m->len = m->len - 1;
    return 1;
}

/* `entry().or_insert(v)`: the address of the value `key` holds, inserted with
 * `value` when it holds none. The key is re-probed rather than taken from a slot
 * index a growth could have moved. */
void *busty_map_or_insert(void *mp, const void *key, const void *value) {
    busty_map *m = (busty_map *)mp;
    size_t found = 0;
    size_t slot = busty_map_probe(m, key, &found);
    if (found == 0) {
        busty_map_put_at(m, slot, key, value);
    }
    return m->vals + slot * m->vsize;
}

void busty_map_free(void *mp) {
    busty_map *m = (busty_map *)mp;
    if (m == NULL) {
        return;
    }
    free(m->states);
    free(m->keys);
    free(m->vals);
    free(m);
}

#ifdef BUSTY_MAP_TEST
#include <stdio.h>
#include <assert.h>

static int failures = 0;

static void check(int ok, const char *what) {
    if (!ok) {
        printf("FAIL %s\n", what);
        failures = failures + 1;
    }
}

int main(void) {
    /* i64 keys of kind 8, i64 values: insert, overwrite, get, remove, iterate. */
    busty_map *m = (busty_map *)busty_map_new(8, 8, 8);
    check(busty_map_len(m) == 0, "empty len");
    int64_t key = 0;
    int64_t value = 0;
    int64_t old = 0;
    int i = 0;
    while (i < 1000) {
        key = i;
        value = i * 3;
        check(busty_map_insert(m, &key, &value, &old) == 0, "insert is new");
        i = i + 1;
    }
    check(busty_map_len(m) == 1000, "len after 1000 inserts");
    i = 0;
    while (i < 1000) {
        key = i;
        int64_t *found = (int64_t *)busty_map_get(m, &key);
        check(found != NULL && *found == i * 3, "get every key");
        i = i + 1;
    }
    key = 500;
    value = 999;
    check(busty_map_insert(m, &key, &value, &old) == 1 && old == 1500, "overwrite returns the old value");
    check(busty_map_len(m) == 1000, "overwrite keeps len");
    /* Remove every odd key, then re-read the even ones and re-insert the odds. */
    i = 0;
    while (i < 1000) {
        key = i;
        if (i % 2 == 1) {
            check(busty_map_remove(m, &key, &old) == 1 && old == i * 3, "remove returns the value");
        }
        i = i + 1;
    }
    check(busty_map_len(m) == 500, "len after removals");
    check(busty_map_contains(m, &key) == 0, "removed key is gone");
    i = 0;
    while (i < 1000) {
        key = i;
        if (i % 2 == 1) {
            value = i;
            check(busty_map_insert(m, &key, &value, &old) == 0, "re-insert");
        }
        i = i + 1;
    }
    check(busty_map_len(m) == 1000, "len after re-inserts");
    size_t seen = 0;
    size_t total = 0;
    size_t slot = busty_map_next(m, 0);
    while (slot != BUSTY_MAP_NONE) {
        int64_t *v = (int64_t *)busty_map_val_at(m, slot);
        total = total + (size_t)*v;
        seen = seen + 1;
        slot = busty_map_next(m, slot + 1);
    }
    check(seen == 1000, "iteration visits every entry once");
    /* Even keys kept i * 3 (500 was overwritten to 999), and every odd key was
     * re-inserted with its index, so the sum is the two halves. */
    size_t expected = 0;
    i = 0;
    while (i < 1000) {
        expected = expected + (size_t)(i % 2 == 0 ? i * 3 : i);
        i = i + 1;
    }
    expected = expected - 1500 + 999;
    check(total == expected, "iteration sums every value");
    /* Entries: probe answers a stable slot, and put_at fills it in. */
    key = 5000;
    size_t found = 0;
    size_t entry = busty_map_probe(m, &key, &found);
    check(found == 0, "entry is new");
    value = 42;
    busty_map_put_at(m, entry, &key, &value);
    check(busty_map_len(m) == 1001, "entry insert counts");
    int64_t *out = (int64_t *)busty_map_get(m, &key);
    check(out != NULL && *out == 42, "entry value is there");
    /* or_insert: the same slot for a key that is there, a new one for a key that
     * is not, and a growth between the two probes leaves neither stale. */
    key = 6000;
    value = 7;
    int64_t *inserted = (int64_t *)busty_map_or_insert(m, &key, &value);
    check(inserted != NULL && *inserted == 7, "or_insert writes a new key");
    *inserted = 8;
    int64_t *again_ptr = (int64_t *)busty_map_or_insert(m, &key, &value);
    check(again_ptr == inserted && *again_ptr == 8, "or_insert keeps an existing value");
    check(busty_map_len(m) == 1002, "or_insert counts once");
    busty_map_free(m);

    /* Strings: a `&str` slot is a pointer and a length, hashed by content. */
    busty_map *s = (busty_map *)busty_map_new(sizeof(char *) + sizeof(size_t), 8, 0);
    struct borrow {
        const char *p;
        size_t n;
    };
    struct borrow k1;
    k1.p = "hello";
    k1.n = 5;
    struct borrow k2;
    k2.p = "helium";
    k2.n = 6;
    value = 11;
    check(busty_map_insert(s, &k1, &value, &old) == 0, "str insert");
    value = 12;
    check(busty_map_insert(s, &k2, &value, &old) == 0, "second str insert");
    struct borrow again;
    again.p = "hello";
    again.n = 5;
    int64_t *sv = (int64_t *)busty_map_get(s, &again);
    check(sv != NULL && *sv == 11, "str get by equal content");
    struct borrow missing;
    missing.p = "hell";
    missing.n = 4;
    check(busty_map_get(s, &missing) == NULL, "str get misses a prefix");
    check(busty_map_len(s) == 2, "str len");
    busty_map_free(s);

    if (failures == 0) {
        printf("ok\n");
        return 0;
    }
    return 1;
}
#endif
