// Shared declarations of the b1C batch (Neon simulation code 0xB24000-0xB28000), written from
// the original's behaviour as the batch functions need them.
#pragma once
#include "neon.h"
#include <new>
#include <utility>

int __stdcall str_icompare(const char* a, const char* b);   // 0xA66760: case-insensitive compare

// 0xB84760: a packed string table (count, base, offsets).
struct StringTable {
    unsigned count;
    const char* base;
    unsigned* offsets;
    StringTable();                   // 0xB84740
    ~StringTable();                  // 0xB84750
    const char* get(unsigned index);
    void load(class ChunkCursor cursor);   // 0xB84780: takes its tables from a chunk
};

// A memory data source (constructor 0xA97040; its base destructor 0x4C5C70 is inline).
struct DataSource {
    const void* data;                // +0x04
    unsigned size;                   // +0x08
    unsigned position;               // +0x0C
    DataSource(const void* data, unsigned size);
    virtual ~DataSource() {}
};

// A cursor over the tagged chunks of a stream (n32; destructor 0xB24610 is inline).
class ChunkCursor {
public:
    int chunk;
    int offset;                      // +0x04
    int size;                        // +0x08
    int consumed;                    // +0x0C
    unsigned tag;                    // +0x10
    unsigned length;                 // +0x14
    int data_start;                  // +0x18
    DataSource stream;               // +0x1C
    ChunkCursor(DataSource* source); // 0xB848E0
    ChunkCursor child();             // 0xB84A20: a cursor over this chunk's contents
    const void* data();              // 0xB848C0: this chunk's payload in memory
    bool next();                     // 0xB84800: moves to the next chunk, false at the end
};

// 0xB24150..0xB24400: a name database: records of key/value name pairs over a string table.
struct NameRecord {                  // 0x18 bytes
    int pad0, pad4;
    int count;                       // +0x08 pairs of this record
    int first;                       // +0x0C index of its first pair
    int pad10, pad14;
};
struct NamePair {
    unsigned key;                    // string index of the name
    unsigned value;                  // string index of the value
};
// The common base of the database objects (vtable 0xD3D4D0, destructor 0xB23F90).
extern "C" void __cdecl free(void* p);
struct DbObject {
    virtual ~DbObject() {}
    static void operator delete(void* p) { free(p); }
};
struct NameDb : DbObject {
    int current;                     // +0x04 selected record
    unsigned record_count;           // +0x08
    NameRecord* records;             // +0x0C
    unsigned pair_count;             // +0x10
    NamePair* pairs;                 // +0x14
    StringTable strings;             // +0x18
    NameDb();                        // 0xB24400
    virtual ~NameDb();               // 0xB23FC0
    bool has_name(const char* text);         // 0xB24150
    const char* find(const char* key);       // 0xB24210
    void load(ChunkCursor cursor);           // 0xB24460
    bool open(const void* data, unsigned size);  // 0xB24510
};

// 0xB247C0..0xB249C0: a counted view over a scene object's item list.
struct ListItem {
    char pad0[0x2C];
    ListItem* link;                  // +0x2C
    ListItem* next();                // 0xA1EFA0: the next item with content, or null
};
struct ItemList {                    // its head doubles as the end marker
    char pad0[0x2C];
    ListItem* head;                  // +0x2C
    ListItem* first() { return head == (ListItem*)this ? 0 : head; }
};
struct ItemOwner {
    char pad0[0x34];
    ItemList items;                  // +0x34
};
// A buffer released through operator delete (begin, end, capacity).
struct PlainBuffer {
    void* begin;
    void* end;
    void* capacity;
    ~PlainBuffer() { release(); }
    void release()
    {
        if (begin)
            operator delete(begin);
        begin = 0;
        end = 0;
        capacity = 0;
    }
};
struct ViewStateBase {               // an XML node (children deleted by the destructor)
    virtual ~ViewStateBase();        // 0xA1F380
    virtual void v04();
    virtual void v08();
    virtual const char* parse(const char* text, void* data);   // +0x0C
    char pad04[0x30];
    bool error;                      // +0x34
    int pad38;
};
struct ViewState : ViewStateBase {   // vtable 0xD04BE4
    PlainBuffer buffer;              // +0x3C
    char pad48[0xC];
    ViewState();                     // 0xA1F7A0
    ItemOwner* root();               // 0xA1EE60: the first element child
    virtual ~ViewState() {}
};
extern bool g_condense_white_space;  // 0xE501D4
struct ItemView : DbObject {         // vtable 0xD3D544
    bool flag4;                      // +0x04
    int value8;                      // +0x08
    bool counted;                    // +0x0C
    int count;                       // +0x10
    ItemOwner* owner;                // +0x14
    ViewState state;                 // +0x18
    ItemView();                      // 0xB24960
    virtual ~ItemView();             // 0xB249C0
    int item_count();                // 0xB247C0
    bool parse(const char* text, int length);   // 0xB24A30
};

// 0xB24B10..0xB24C90: islands of connected bodies. A rigid body starts with its own island
// record, whose root names the island it belongs to (n33).
class RigidBody;
class ContactBase {
public:
    char pad0[0x0F];
    bool is_contact;                 // +0x0F
    ContactBase* next;               // +0x10 next joint of the island
    void refresh_indices();          // 0xB82850: copies its bodies' island indices
    void settle();                   // 0xAEEC80
};
class Contact : public ContactBase {
public:
    void settle();                   // 0xB0CCC0
};
struct IslandWorld {
    char pad0[0x50];
    class PhysIslandRef* islands;    // +0x50
};
class PhysIslandRef {
public:
    ContactBase* first_joint;        // +0x00
    ContactBase* last_joint;         // +0x04
    RigidBody* first_body;           // +0x08
    RigidBody* last_body;            // +0x0C
    PhysIslandRef* next;             // +0x10 world list
    PhysIslandRef* prev;             // +0x14
    PhysIslandRef* root;             // +0x18
    int pad1C;
    unsigned body_count;             // +0x20
    unsigned joint_count;            // +0x24
    int pad28;
    bool in_island;                  // +0x2C
    bool skip_fixed;                 // +0x2D
    void init(RigidBody* body, IslandWorld* world);         // 0xB24B10
    void add_body(RigidBody* body);                         // 0xB24B60
    void merge(PhysIslandRef* other, IslandWorld* world);   // 0xB24BC0
    void index_members();                                   // 0xB24C90
};
class RigidBody : public PhysIslandRef {
public:
    char pad30[0x2CC];
    RigidBody* next_in_island;       // +0x2FC
    char pad300[0x104];
    unsigned island_slot;            // +0x404
    char pad408[0xC];
    bool fixed;                      // +0x414
};

// 0xB25140..0xB25670: a task group (vtable 0xD3D57C) that sleeps on its own wake event and on
// the done events of the tasks that joined it (at most 0x40 events).
struct Event {                       // a Win32 event wrapper (vtable 0xD316AC)
    virtual void v00();
    virtual void wait(int timeout);  // +0x04
    virtual void v08();
    virtual int result();            // +0x0C
    virtual bool take(int* code);    // +0x10
    virtual void set();              // +0x14
    int handle;
    Event(int manual, int initial);  // 0xA6FDF0
    ~Event();                        // 0xA6FE20: closes the handle
};
int __stdcall wait_for_multiple(Event** events, unsigned count, int timeout, int all,
                                unsigned* index);   // 0xA7D530
struct EventList {
    Event* items[0x40];
    unsigned count;                  // +0x100
    int add(Event* event)
    {
        if (count >= 0x40)
            return neon_error(0x21, "Waitable list is full. max=%d", 0x40);
        items[count] = event;
        ++count;
        return 0;
    }
    int remove(Event* event);        // 0xB255B0
};
struct Job {
    virtual void v00();
    virtual void run();              // +0x04
};
class IslandBody;
class PhysIsland {                   // a task that can join groups
public:
    char pad0[0xC0];
    Event done;                      // +0xC0
    Job* take_ready();               // 0xA7D670
};
// The group's member set: an ordered tree keyed by pointer. Its insert is one folded
// instantiation shared with the group sets of the members, hence the IslandBody key type.
struct SetNode {
    SetNode* left;
    SetNode* parent;
    SetNode* right;
    PhysIsland* value;               // +0x0C
    char color;
    bool is_nil;                     // +0x11
};
struct SetIter {
    SetNode* node;
    SetIter(SetNode* n) : node(n) {}
    SetIter& operator++();           // 0x8B4F30
    SetIter& operator--();           // 0xA6BD50
    PhysIsland* operator*() const { return node->value; }
    bool operator==(const SetIter& o) const { return node == o.node; }
    bool operator!=(const SetIter& o) const { return node != o.node; }
};
struct PtrLess {
    bool operator()(const void* a, const void* b) const { return a < b; }
};
struct BodySet {
    PtrLess comp;
    int alloc[3];
    SetNode* head;                   // +0x10
    unsigned size;                   // +0x14
    std::pair<SetNode*, bool> insert(IslandBody* const& key);   // 0xB259B0
    SetIter find(IslandBody* const& key);                       // 0xAA31D0
    SetIter erase(SetIter where);                               // 0xA6D1F0
    void rotate_left(SetNode* where);                           // 0xB25620
    void rotate_right(SetNode* where);                          // 0xA7DA10
    SetIter insert_at(bool add_left, SetNode* where, IslandBody* const& key);   // 0xB257C0
    SetNode* buy_node(SetNode* left, SetNode* parent, SetNode* right, PhysIsland* const& value,
                      char color);                              // 0xA6BDB0
    void erase_tree(SetNode* root);                             // frees a subtree
    SetNode* copy(SetNode* root, SetNode* where);               // 0xB25670
    void copy_from(const BodySet& right);                       // 0xB25720
    static SetNode*& left_of(SetNode* node) { return node->left; }
    static SetNode*& parent_of(SetNode* node) { return node->parent; }
    static SetNode*& right_of(SetNode* node) { return node->right; }
    static bool is_nil(SetNode* node) { return node->is_nil; }
    SetNode*& root() const { return parent_of(head); }
    SetNode*& leftmost() const { return left_of(head); }
    SetNode*& rightmost() const { return right_of(head); }
    static SetNode* min_node(SetNode* node)
    {
        while (!is_nil(left_of(node)))
            node = left_of(node);
        return node;
    }
    static SetNode* max_node(SetNode* node)
    {
        while (!is_nil(right_of(node)))
            node = right_of(node);
        return node;
    }
    SetIter begin() { return SetIter(head->left); }
    SetIter end() { return SetIter(head); }
};
struct TaskBase {
    virtual ~TaskBase();             // 0x40EF70
    bool running;                    // +0x04
    Event started;                   // +0x08
    Event finished;                  // +0x10
    int pad18, pad1C;
    void stop();                     // 0xA6FF20
};
class IslandBody : public TaskBase {
public:
    BodySet members;                 // +0x20
    Event wake;                      // +0x38
    EventList events;                // +0x40
    void poll();                                 // 0xB25140
    bool leave(PhysIsland* island);              // 0xB251F0
    bool can_join(PhysIsland* island);           // 0xB25250
};

// Callback nodes (0xB26A80 and its neighbours): a named pool node that carries a
// stack-style callback object with one value.
struct NamedNode;
struct PostedValue : Callback {      // vtable 0xD3D684
    int value;
    PostedValue(int v) : value(v) {}
    virtual void invoke();
    NamedNode* clone(int owner, const char* name); // 0xB26A80
    PoolNode* make_node(int a, int b);             // 0xB26AF0
};
struct NodePool {
    void* allocate();                // 0xBB08A0
};
extern NodePool* named_pool;         // 0xF60C68
struct NamedNode {                   // base vtable 0xD46F20
    virtual void v00();
    int pad4, owner, padC, pad10;
    NamedNode(int owner, const char* name); // 0xBAE610
    static void* operator new(size_t) { return named_pool->allocate(); }
    static void operator delete(void* p);
};
struct PostedValueNode : NamedNode { // vtable 0xD4A928
    PostedValue callback;            // +0x14
    PostedValueNode(int owner, const char* name, const PostedValue& from)
        : NamedNode(owner, name), callback(from) {}
    virtual void v00();
};
struct IntCallbackNode : NamedNode {
    IntCallback callback;            // +0x14
    IntCallbackNode(int owner, const char* name, const IntCallback& from)
        : NamedNode(owner, name), callback(from) {}
    virtual void v00();
};
struct PostedPoolNode : PoolNode {
    PostedValue callback;            // +0x10
    PostedPoolNode(int a, int b, const PostedValue& from) : PoolNode(a, b), callback(from) {}
    virtual void v00();
};
struct IntPoolNode : PoolNode {
    IntCallback callback;            // +0x10
    IntPoolNode(int a, int b, const IntCallback& from) : PoolNode(a, b), callback(from) {}
    virtual void v00();
};
// An integer callback that can copy itself into a node.
struct IntCallbackEx : IntCallback {
    NamedNode* clone(int owner, const char* name); // 0xB27930
    PoolNode* make_node(int a, int b);             // 0xB279A0
};
// The dispatcher with a posted-value entry point.
struct PostDispatcher : Dispatcher {
    int dispatch_posted(int a, int b, int value);  // 0xB269A0
};
// A receiver whose second virtual takes a callback.
struct ValueSink {
    virtual void v00();
    virtual int receive(int a, int b, Callback* callback); // +0x04
    int receive_value(int a, int b, int value);            // 0xB26930
};
int neon_dispatch(int a, int b, Callback* callback); // 0xB9A1B0
int post_int(int a, int b, int value);               // 0xB278C0

// Resources with an engine-heap buffer (0xB25F80..0xB26D30).
struct Heap {
    virtual void v00();
    virtual void v04();
    virtual void* alloc(unsigned size, int flags); // +0x08
    virtual void v0c();
    virtual void free(void* p);                     // +0x10
};
extern Heap* neon_heap;              // 0xEC09D0
class SceneNodeBase {
public:
    SceneNodeBase(int type, int parent); // 0xBA0200
    virtual ~SceneNodeBase();            // 0xBA07D0
    char pad04[0x28];
};
struct ValueKey {
    int pad0, pad4;
    unsigned id;                     // +0x08
};
struct ValueEntry {
    unsigned id;
    int value;
};
struct ValueTable : SceneNodeBase {     // vtable 0xD3D5C0
    ValueEntry* entries;             // +0x2C
    bool loaded;                     // +0x30
    int count;                       // +0x34
    ValueTable(int type, int parent)
        : SceneNodeBase(type, parent), entries(0), loaded(false), count(0) {}
    virtual ~ValueTable();                       // 0xB25FF0
    int find(const ValueKey* key);               // 0xB25C00
    int copy_to(ValueTable* other, int unused);  // 0xB25F80
};
struct ValueItem {
    char pad0[0x44];
    unsigned id;                     // +0x44
};
struct ValueBuffer : SceneNodeBase { // vtable 0xD3D730
    char pad2C[0x18];
    unsigned count;                  // +0x44
    bool loaded;                     // +0x48
    ValueItem** data;                // +0x4C, sorted by id
    ValueItem* cached;               // +0x50
    unsigned cached_id;              // +0x54
    virtual ~ValueBuffer();                      // 0xB26D30
    void sort();                                 // 0xB26BF0
    ValueItem* find(const ValueKey* key);        // 0xB26DA0
};
SceneNodeBase* create_value_table(int type, int parent); // 0xB26160
