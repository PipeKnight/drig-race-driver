// 0xB73910: builds the description of the movement-state element and hands it to the
// generic element builder (0xB70870). Two field lists are filled (an empty name,
// "defaultValue", "start", ... and an empty name, "speed", "travelDirection"); each is
// put into a name-keyed tree ("travelDirectionRange", "movementStateElement") together
// with a small type object (vtables 0xD424C0, 0xD424C8; base 0xCE7724).
// The tree and the lists use a heap allocator passed by value; the allocator copy is the
// out-of-line 0x46A760. The tree is created inline (head node from 0xACEA50, inserts
// through 0xACF300) and torn down inline (0xACF490, then the heap's free slot).
// Fuzzy (99%): the map entry is a (name, info) pair, which puts the field-list and type
// addresses in registers before the name is built. Only stack homes still differ: the
// original reuses the allocator-copy temporaries' slots for later objects (frame 0x168
// against 0x178).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <stddef.h>
#include "neon.h"

void __stdcall str_copy(char* dst, const char* src, int capacity);   // 0xA66940

class Heap {
public:
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);     // slot 2
    virtual void v3();
    virtual void free(void* p);                      // slot 4
};

struct HeapAlloc {
    Heap* heap;
    HeapAlloc(const HeapAlloc& o) : heap(o.heap) {}
    HeapAlloc copy() const;                          // 0x46A760
};

struct Field {
    const char* name;
    int index;
    Field(const char* name, int index);              // 0xB766F0
    ~Field();                                        // 0xB76710
};

struct FieldList {
    HeapAlloc alloc;
    Field* first;
    Field* last;
    Field* end;
    explicit FieldList(const HeapAlloc& a);          // 0xB767C0
    ~FieldList();                                    // 0xB767B0
    void add(const Field& f);                        // 0xB76800
};

class ElementType {
public:
    virtual void describe();
    ~ElementType() {}
};
class RangeType : public ElementType { public: void describe(); };     // vtable 0xD424C0
class StateType : public ElementType { public: void describe(); };     // vtable 0xD424C8

template <int N>
struct FixedName {
    int capacity;
    char* text;
    char storage[N];
    FixedName(const char* s) : capacity(N), text(storage) { str_copy(text, s, N); }
    FixedName(const FixedName& o) : capacity(N), text(storage) { str_copy(text, o.text, N); }
};

struct ElementInfo {
    FieldList* fields;
    ElementType* type;
    ElementInfo(FieldList* f, ElementType* t) : fields(f), type(t) {}
};

struct ElementEntry {
    FixedName<0x80> name;
    ElementInfo info;
    ElementEntry(const FixedName<0x80>& n, const ElementInfo& i) : name(n), info(i) {}
};

struct TreeNode {
    TreeNode* left;
    TreeNode* parent;
    TreeNode* right;
    char value[0x90];
    char color;
    char is_nil;
};

struct TreeIter {
    TreeNode* node;
    TreeIter(TreeNode* n) : node(n) {}
};

struct InsertResult { TreeIter it; bool inserted; };

struct TreeNodes {
    char compare;
    HeapAlloc node_alloc;
    __forceinline TreeNodes(HeapAlloc a) : node_alloc(a.copy()) {}
};

struct TreePtrs : TreeNodes {
    HeapAlloc ptr_alloc;
    __forceinline TreePtrs(HeapAlloc a) : TreeNodes(a.copy()), ptr_alloc(a.copy()) {}
};

struct TreeValues : TreePtrs {
    HeapAlloc value_alloc;
    __forceinline TreeValues(HeapAlloc a) : TreePtrs(a.copy()), value_alloc(a.copy()) {}
};

struct ElementTree : TreeValues {
    TreeNode* head;
    int size;

    __forceinline ElementTree(HeapAlloc a) : TreeValues(a.copy())
    {
        head = buy_node();
        head->is_nil = 1;
        head->parent = head;
        head->left = head;
        head->right = head;
        size = 0;
    }
    ~ElementTree()
    {
        erase(head->left, head);
        if (node_alloc.heap)
            node_alloc.heap->free(head);
    }
    TreeNode* buy_node();                                              // 0xACEA50
    InsertResult insert(const ElementEntry& e);                        // 0xACF300
    TreeIter erase(TreeNode* first, TreeNode* last);                   // 0xACF490
};

class ElementBuilder {
public:
    int build(int a, int b, ElementTree* elements);                    // 0xB70870
    int build_movement_state(int a, int b, HeapAlloc alloc);
};

int ElementBuilder::build_movement_state(int a, int b, HeapAlloc alloc)
{
    ElementTree elements(alloc);

    FieldList range(alloc);
    range.add(Field("id", 0));
    range.add(Field("defaultValue", 1));
    range.add(Field("start", 2));
    range.add(Field("end", 3));
    RangeType range_type;
    elements.insert(ElementEntry(FixedName<0x80>("travelDirectionRange"), ElementInfo(&range, &range_type)));

    FieldList state(alloc);
    state.add(Field("id", 0));
    state.add(Field("speed", 1));
    state.add(Field("travelDirection", 2));
    StateType state_type;
    elements.insert(ElementEntry(FixedName<0x80>("movementStateElement"), ElementInfo(&state, &state_type)));

    return build(a, b, &elements);
}
