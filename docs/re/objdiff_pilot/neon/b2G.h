// Shared declarations of batch b2G (objdiff 5% push, Neon 0xB80000-0xB85000): collision
// simplex, contact records, stream readers and the model/string-table loaders.
// Layouts are written from the original's behaviour as the b2G functions need them.
#pragma once
#include <xmmintrin.h>

// The point simplex of the convex distance query: a vertex count, then 16-byte aligned
// support points (two arrays of four) and one weight per vertex.
struct Simplex {
    unsigned char count;
    void remove(unsigned char index); // 0xB81870: moves the last vertex into the slot
    void keep(const bool* used);
};

// Physics joints (docs/JOINTS_RESEARCH.md). A joint links two bodies; each body keeps the
// heads of two joint lists, and the world keeps one more. Not includable together with b1C.h,
// which spells ContactBase and PhysIslandRef with padding only.
class WorldJoint;
class PhysIslandRef {
public:
    char pad0[0x18];
    PhysIslandRef* root;             // +0x18
    char pad1C[0x10];
    bool in_island;                  // +0x2C
    void wake_island(int slot);      // 0xB24E70
};
class JointBody : public PhysIslandRef {
public:
    char pad30[0x2F0];
    WorldJoint* joints_a;            // +0x320 joints whose first body this is
    WorldJoint* joints_b;            // +0x324 joints whose second body this is
    char pad328[0xD8];
    int island_slot;                 // +0x400, -1 when not in an island
    PhysIslandRef* island() { return in_island ? root : 0; }
};
struct JointAnchor {                 // a non-dynamic second body
    char pad0[0x54];
    WorldJoint* joints;              // +0x54
};
struct JointWorld {
    char pad0[0x1C];
    WorldJoint* joints;              // +0x1C
    char pad20[0x7B0];
    int step;                        // +0x7D0
};
struct JointBodies {
    JointBody* body0;
    union {
        JointBody* body1;
        JointAnchor* anchor;
    };
    bool anchored;                   // body1 is a JointAnchor
    bool flag9;
};
struct JointDesc {
    JointWorld* world;
    JointBodies bodies;              // +0x04
};
class __declspec(align(16)) ContactBase { // vtable 0xD42794
public:
    ContactBase();                                   // 0xB82880
    ContactBase(const JointBodies* bodies);          // 0xB827F0
    virtual ~ContactBase();
    void set_active(bool active);                    // 0xB827C0
    void refresh_indices();                          // 0xB82850

    JointBody* body0;                // +0x04
    union {
        JointBody* body1;            // +0x08
        JointAnchor* anchor_body;    // +0x08 when anchored
    };
    bool anchored;                   // +0x0C
    ContactBase* island_next;        // +0x10
    ContactBase* island_prev;        // +0x14
    void* island;                    // +0x18
    int slot0;                       // +0x1C
    int slot1;                       // +0x20
    bool flag24;                     // +0x24
    JointWorld* world;               // +0x28 (set by the derived joints)
    int field2C;
};
struct JointLink {
    WorldJoint* prev;
    WorldJoint* next;
};
class WorldJoint : public ContactBase { // vtable 0xD42784
public:
    WorldJoint(const JointDesc* desc);
    virtual ~WorldJoint();
    void remove();                   // 0xB82430: unlinks the joint from its lists

    JointLink world_link;            // +0x30
    JointLink link_a;                // +0x38
    JointLink link_b;                // +0x40
    bool flag48;
    int step;                        // +0x4C
    int field50;
};

// Byte streams (n32): +0x14 reads and +0x1C writes raw bytes, +0x48 size, +0x4C position.
struct DataSource;
class DataStream {
public:
    DataStream(DataSource* source);                  // 0xA96F60
    ~DataStream();
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10();
    virtual void read(void* to, int size);           // +0x14
    virtual void v18();
    virtual void write(const void* from, int size);  // +0x1C
    virtual void v20(); virtual void v24();
    virtual void seek(int position);                 // +0x28
    virtual void sync();                             // +0x2C: called before a seek
    virtual void v30(); virtual void v34(); virtual void v38(); virtual void v3c();
    virtual void v40(); virtual void v44();
    virtual int size();                              // +0x48
    virtual int position();                          // +0x4C
    char pad04[0x10];
};

inline unsigned swap_bytes(unsigned v)
{
    return ((v & 0xFF0000 | v >> 16) >> 8) | ((v & 0xFF00 | v << 16) << 8);
}

// Reads and writes words of a stream in the file's byte order (1 = native).
struct StreamReader {
    DataStream* stream;
    int byte_order;                                  // +0x04
    StreamReader(DataStream* s);                     // 0xB82E50
    void read(int* value);                           // 0xB82FC0
    void write(int value);                           // 0xB82BC0
};

#ifdef B2G_NAMES
// The type-name registry: interned copies of type names in a hash set, the text allocated on
// the registry's own heap. The set's lookup and erase have the same code as the MessageHub
// map's (b2A.h); the linker folded them under the map's names.
#define B2A_STL
#include "b2A.h"
#include <hash_set>
typedef stdext::hash_set<const char*, stdext::hash_compare<const char*, TypeNameLess>,
                         HeapAllocator<const char*> > NameSet;
typedef std::list<const char*, HeapAllocator<const char*> > NameList;  // the set's node list
bool __stdcall str_copy(char* to, const char* from, int size);  // 0xA66940

// The heap interface past b2A.h's five slots: slot 5 drops every allocation at once.
struct HeapReset {
    virtual void v0(); virtual void v1(); virtual void v2(); virtual void v3(); virtual void v4();
    virtual void reset();                        // slot 5
};
inline void reset_heap(Heap* heap) { reinterpret_cast<HeapReset*>(heap)->reset(); }

class TypeKey {
public:
    TypeKey();                                   // 0xA8FE10
    TypeKey(const char* name);                   // 0xA8FE20
    const char* name;
};

class TypeRegistry {
public:
    TypeRegistry(const ArenaHandle& source, unsigned node_bytes, unsigned text_bytes);
    ~TypeRegistry();                             // 0xB83390
    TypeKey find(const char* name);              // 0xB830F0
    void remove(const char* name);               // 0xB83150
    NameSet::iterator add(const char* text, unsigned length);   // 0xB831B0
    TypeKey intern(const char* text);            // 0xB83210

    ArenaHandle arena;
    BlockHeap node_heap;                         // +0x04: the set's nodes and buckets
    BlockHeap name_heap;                         // +0x74: the name texts
    NameSet names;                               // +0xE4
};
#endif

#ifdef B2G_GLYPHS
// Font glyph lookup: glyph sets keyed by one UTF-8 character (the model loader fills it).
#define B2A_STL
#include "b2A.h"
#include <map>
struct Utf8Char {
    char bytes[8];                               // one UTF-8 sequence
    int code;                                    // +0x08, -1 when empty
    bool valid;                                  // +0x0C
    Utf8Char(const char* text);                  // 0xA80450
    Utf8Char(const Utf8Char& other);             // 0xA80290
    explicit Utf8Char(unsigned code);            // 0xA802D0: encodes one code point
    bool operator==(const Utf8Char& other) const;// 0xA80010
    bool operator<(const Utf8Char& other) const; // 0xA80130
    bool operator!=(const Utf8Char& other) const;// 0xA800B0
    void clear() { bytes[0] = 0; code = -1; valid = false; }
};
const Utf8Char& fallback_glyph_char();          // 0xA6D900: the character drawn for missing glyphs
// Scene objects carry a type test at vtable slot 1; glyph nodes chain through +0x40.
struct SceneObject {
    virtual void v0();
    virtual bool is_a(const void* type);         // slot 1
    char pad04[0x3C];
    SceneObject* next;                           // +0x40
    char pad44[0xAC];
    SceneObject* children;                       // +0xF0
};
extern const char font_model_type[];             // 0xF5F3C8
extern const char glyph_node_type[];             // 0xF5F6C8
struct FontEntry {
    int pad0;
    SceneObject* model;                          // +0x04
    char pad08[0x5C];
    unsigned code;                               // +0x64: code point the entry draws
};
struct FontArray {
    char pad0[0x2000];
    int count;                                   // +0x2000
    FontEntry* get(int index);                   // 0xA8EC40
};
struct FontSource {
    void prepare();                              // 0xB5B0F0
    char pad0[8];
    FontArray entries;                           // +0x08
};
struct FontOwner {
    char pad0[0xBC];
    FontSource* fonts;                           // +0xBC
};
// The glyph nodes drawn for one character (vtable 0xD427A4, 0x14 bytes).
struct GlyphSet {
    explicit GlyphSet(Heap* heap) : nodes(HeapAllocator<SceneObject*>(heap)) {}
    virtual ~GlyphSet() {}                       // deleting destructor 0xB84690
    static void* operator new(size_t size, Heap* heap) { return heap->alloc(size, 1); }
    static void operator delete(void* p, Heap* heap) { heap->free(p); }
    static void operator delete(void* p) { free(p); }
    std::vector<SceneObject*, HeapAllocator<SceneObject*> > nodes; // +0x04
};
typedef std::map<Utf8Char, GlyphSet*, std::less<Utf8Char>,
                 HeapAllocator<std::pair<const Utf8Char, GlyphSet*> > > GlyphMap;
class GlyphTable {
public:
    GlyphTable(Heap* heap, FontOwner* owner);    // 0xB83DA0
    virtual ~GlyphTable();                       // vtable 0xD427A8
    GlyphSet* find(Utf8Char& ch);                // 0xB83990
    Heap* heap;                                  // +0x04: the map's nodes
    FontOwner* owner;                            // +0x08
    GlyphMap glyphs;                             // +0x0C
    GlyphSet* fallback;                          // +0x24: shown for characters the font lacks
};
// units.json names 0xB83A30 ModelLoader::ensure_loaded; its layout is the glyph table's.
class ModelLoader : public GlyphTable {
public:
    void ensure_loaded();                        // 0xB83A30
};
#endif

#ifdef B2G_CHUNKS
// The chunk cursor of b1C.h, its stream at +0x1C seen as the DataStream it is used as here.
class ChunkCursor {
public:
    int chunk;
    int offset;                      // +0x04
    unsigned size;                   // +0x08
    int consumed;                    // +0x0C
    int tag;                         // +0x10
    int length;                      // +0x14
    int data_start;                  // +0x18
    DataStream stream;               // +0x1C
    bool next();                     // 0xB84800
};
#endif
