// 0x00B72A00: rebuilds a tree of nodes from a flat stream of words. Each
// record starts with a tag (0 = branch, 1 = leaf); a branch reads its
// children recursively. Optional global listeners see every record.
// Layouts beyond the offsets used here are unknown.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).

class Allocator
{
public:
    virtual ~Allocator();
    virtual void release(void* p);
    virtual void* allocate(unsigned size, int align); // slot 2
};

class AllocRef
{
public:
    AllocRef(Allocator* a) : allocator(a) {}
    AllocRef(const AllocRef& o) : allocator(o.allocator) {}
    Allocator* allocator;
};

inline void* operator new(unsigned size, Allocator* a) { return a->allocate(size, 1); }
inline void operator delete(void* p, Allocator* a) { a->release(p); }

class TreeListener
{
public:
    virtual ~TreeListener();
    virtual void visit(int depth, const int* record); // slot 1
};

extern TreeListener* g_branch_listener; // 0xF5E174
extern TreeListener* g_leaf_listener;   // 0xF5E178

class TreeNode
{
public:
    TreeNode(AllocRef owner, int kind); // 0xAD5150
    virtual ~TreeNode();
    AllocRef owner;
    struct TreeNode** children; // +0x08, branches only
    int reserved[4];
};

class TreeLeaf : public TreeNode
{
public:
    TreeLeaf(AllocRef owner, const int* record) : TreeNode(owner, 0), value(*record) {}
    virtual ~TreeLeaf();
    int value; // +0x1C
};

class TreeBranch : public TreeNode
{
public:
    TreeBranch(AllocRef owner, unsigned count, const int* record, const char* name); // 0xB73130
    int extra[2]; // size 0x24
};

struct CountTable
{
    unsigned* counts;
};

class TreeReader
{
public:
    TreeNode* read(const int** cursor, int* remaining, int depth);

    Allocator* allocator;      // +0x00
    int pad04;
    CountTable* child_counts;  // +0x08
    int pad0c;
    const char** names;        // +0x10
};

TreeNode* TreeReader::read(const int** cursor, int* remaining, int depth)
{
    TreeNode* node = 0;
    int tag = *(*cursor)++;
    --*remaining;
    switch (tag)
    {
    case 0:
    {
        const int* record = (*cursor)++;
        --*remaining;
        if (g_branch_listener)
            g_branch_listener->visit(depth, record);
        unsigned* counts = child_counts->counts;
        int rec = *record;
        unsigned count = counts[rec];
        node = new (allocator) TreeBranch(AllocRef(allocator), count, record, names[*record]);
        for (unsigned i = 0; i < count; ++i)
            node->children[i] = read(cursor, remaining, depth + 1);
        break;
    }
    case 1:
    {
        const int* record = (*cursor)++;
        --*remaining;
        if (g_leaf_listener)
            g_leaf_listener->visit(depth, record);
        node = new (allocator) TreeLeaf(AllocRef(allocator), record);
        break;
    }
    }
    return node;
}
