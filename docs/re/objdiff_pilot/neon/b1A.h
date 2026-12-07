// Shared declarations of the b1A batch (Neon code at 0xA65120-0xA68000), written from the
// original's behaviour as the functions need them. Padding stands for untouched fields.
#pragma once
#include <stddef.h>
#include <string.h>

// The hash registry of the bundled LibTomCrypt (public domain): 32 descriptors of 0x68 bytes at
// 0xEBFC98, functions return CRYPT_* codes (0 = success).
#ifdef __cplusplus
extern "C" {
#endif
enum { CRYPT_OK = 0, CRYPT_BUFFER_OVERFLOW = 6, CRYPT_INVALID_HASH = 11, CRYPT_MEM = 13 };
enum { TAB_SIZE = 32 };
typedef struct hash_state hash_state;
struct ltc_hash_descriptor {
    const char* name;                // +0x00
    unsigned char ID;                // +0x04
    unsigned long hashsize;          // +0x08
    unsigned long blocksize;         // +0x0C
    unsigned long OID[16];           // +0x10
    unsigned long OIDlen;            // +0x50
    int (*init)(hash_state* md);                                              // +0x54
    int (*process)(hash_state* md, const unsigned char* in, unsigned long n); // +0x58
    int (*done)(hash_state* md, unsigned char* out);                          // +0x5C
    int (*test)(void);                                                        // +0x60
    int (*hmac_block)(const unsigned char* key, unsigned long keylen,
                      const unsigned char* in, unsigned long inlen,
                      unsigned char* out, unsigned long* outlen);             // +0x64
};
extern struct ltc_hash_descriptor hash_descriptor[TAB_SIZE];
int hash_is_valid(int idx);                                  // 0xA66620
void* ltc_malloc(size_t n);                                  // 0xA33F30 (engine allocator)
void ltc_free(void* p);                                      // 0xA35A80
int hash_memory(int hash, const unsigned char* in, unsigned long inlen,
                unsigned char* out, unsigned long* outlen);  // 0xA65B40
int find_hash(const char* name);                             // 0xA65BF0
int register_hash(const struct ltc_hash_descriptor* hash);   // 0xA65C50
enum { CRYPT_INVALID_ARG = 16 };
typedef unsigned __int64 ulong64;
struct tiger_state {
    ulong64 state[3];                // +0x00
    ulong64 length;                  // +0x18 bits hashed so far
    unsigned long curlen;            // +0x20 bytes waiting in buf
    unsigned char buf[64];           // +0x24
};
int tiger_process(hash_state* md, const unsigned char* in, unsigned long inlen); // 0xA66410
int tiger_done(hash_state* md, unsigned char* out);                              // 0xA664B0
#ifdef __cplusplus
}
#endif

#ifdef __cplusplus
// An intrusively reference-counted object: a virtual destructor and a count at +0x04.
struct RefCounted {
    virtual ~RefCounted();
    volatile int refs;               // +0x04, shared between threads
};

// The reader base class (destructor 0xA64C90).
struct ReaderBase {
    virtual ~ReaderBase();
    bool ready();                    // 0xA64CC0
    char pad04[0xB4];
};

// A reader that holds one reference to its data block (vtable 0xD2EF08).
struct BlockReader : ReaderBase {
    RefCounted* block;               // +0xB8
    virtual ~BlockReader();
};

// Bounded copy out of a serialised block: copies `size` bytes at `offset` into `out` and
// advances `*next`; false when the block is too short (0xA37210).
bool read_block(const void* block, unsigned block_size, unsigned offset, unsigned* next,
                void* out, unsigned size);

// Six words of trailing record data, zeroed on construction.
struct RecordTail {
    int words[6];
    void clear() { words[0] = 0; words[1] = 0; words[2] = 0; words[3] = 0; words[4] = 0; words[5] = 0; }
};

// A fixed record decoded from a 128-byte serialised block (0xA65830 builds, 0xA65880 reads).
struct BlockRecord {
    int id;                          // +0x00
    char kind;                       // +0x04
    int a, b, c;                     // +0x08
    __int64 time0;                   // +0x18
    __int64 time1;                   // +0x20
    char name[0x40];                 // +0x28
    RecordTail tail;                 // +0x68
    BlockRecord();
    void read(const void* block);
};
#endif

#ifdef __cplusplus
bool __stdcall wildcard_match(const char* pat, const char* str); // 0xA667C0
#endif

#ifdef __cplusplus
#include <stdio.h>
#include <stdlib.h>
// Output stream base (vtable 0xCB81D0); the destructor 0xA7EC40 lives elsewhere.
struct OutStream {
    virtual ~OutStream();
    virtual void v04();
    virtual bool close();                 // slot +8
    static void operator delete(void* p) { free(p); }
};
// Text file writer (vtable 0xD30FB0).
struct FileWriter : OutStream {
    char pad04[0x100];
    FILE* file;                           // +0x104
    virtual ~FileWriter();
    bool open(const char* path);          // 0xA66A50
};
#endif

#ifdef __cplusplus
int __stdcall neon_fail(int code);        // 0xA67290: reports code, returns it
// Critical-section wrapper (Enter/Leave thunks 0xA66680/0xA66690).
struct CritSec {
    char cs[0x18];                        // CRITICAL_SECTION
    void enter();
    void leave();
};
struct QueueNode {
    QueueNode* next;
    int value;
};
struct QueueBase {
    virtual ~QueueBase();
};
// Allocator interface, a second base of the queue (vptr at +4).
struct QueueHeap {
    virtual void h00();
    virtual void h04();
    virtual void* alloc(unsigned size, int align); // +8
    virtual void h0c();
    virtual void release(void* p);                 // +0x10
};
// Thread-safe FIFO of ints.
struct IntQueue : QueueBase, QueueHeap {
    char pad08[0x78];
    CritSec lock;                         // +0x80
    QueueNode* head;                      // +0x98
    QueueNode* tail;                      // +0x9c
    bool peek(int* out);                  // 0xA66BB0
    int push(int value);                  // 0xA66C30
    bool pop(int* out);                   // 0xA66D50
};
#endif

#ifdef __cplusplus
unsigned __stdcall neon_strlen(const char* text);                  // 0xA66860: 0 for a null pointer
int __stdcall neon_strncmp(const char* a, const char* b, unsigned n); // 0xA667A0
int neon_error(int code, const char* format, ...);                 // 0xA67190
// Text buffer with a fixed capacity.
struct TextBuf {
    int capacity;
    char* text;                           // +4
    int trim_front(unsigned count);       // 0xA67550
    bool find_last(const char* sub, unsigned* pos); // 0xA67610
    int replace_all(const char* from, const char* to); // 0xA67420
};
#endif

#ifdef __cplusplus
// Parsed document tree (0xA1Exxxx).
struct XmlAttr {
    char pad00[0x10];
    const char* name;                     // +0x10
    int has_name;                         // +0x14
    char pad18[4];
    const char* value;                    // +0x1c
    int has_value;                        // +0x20
    char pad24[8];
    XmlAttr* link;                        // +0x2c: first attribute in a list head
    XmlAttr* next();                      // 0xA1EFA0
};
struct XmlNode {
    char pad00[0x10];
    int type;                             // +0x10: 1 element, 4 text
    XmlNode* first_child;                 // +0x14
    char pad18[4];
    const char* text;                     // +0x1c
    int has_text;                         // +0x20
    char pad24[0x10];
    XmlAttr attrs;                        // +0x34: list head
    XmlNode* first_element();             // 0xA1EE60
    XmlNode* next_element();              // 0xA1EE90
    XmlNode* next_element(const char* name); // 0xA1F4F0
    const char* find_attribute(const char* name); // 0xA202D0
};
// Packed binary form of the same document.
struct DbRow {
    int name;                             // string id
    int value;                            // string id
    int attr_count;                       // +8
    int first_attr;                       // +0xc
    int element_count;                    // +0x10
    int pad14;
};
struct DbCell {
    int name;                             // string id
    int value;
    DbCell() {}
};
struct DbTable {
    DbRow row(unsigned index);            // 0xB24350
    const char* string(int id);           // 0xB24340
    DbCell cell(unsigned index);          // 0xB243D0
};
// Reads one element either from a tree or from the packed table.
int __stdcall neon_strcmp(const char* a, const char* b);   // 0xA66720
int __stdcall neon_stricmp(const char* a, const char* b);  // 0xA66760
struct XmlCursor {
    const char* filter;                   // +0: element name to visit, or null
    int index;                            // +4
    char pad08[0x10];
    int count;                            // +0x18
    int base;                             // +0x1c
    DbTable* table;                       // +0x20
    XmlNode* first;                       // +0x24
    XmlNode* node;                        // +0x28
    const char* text();                   // 0xA67790
    const char* name();                   // 0xA67800
    const char* attribute_name(int n);    // 0xA67860
    int element_count();                  // 0xA67910
    int attribute_count();                // 0xA67980
    const char* attribute_value(int n);   // 0xA679E0
    const char* find_attribute(const char* name); // 0xA67A90
    bool get_bool(const char* name, bool* out); // 0xA67B90
    bool next();                          // 0xA67BE0
    void rewind();                        // 0xA67C70
};
#endif

#ifdef __cplusplus
int neon_errno_from_os(int os_error);                       // 0xA67020
bool neon_error_hook(int err, const char* message, const char* file, int line,
                     const char* function);                 // 0xA94940
void debug_print(const char* format, ...);                  // 0x5B7280
int neon_report(const char* file, int line, const char* function, int err,
                const char* format, ...);                   // 0xA671B0
#endif
