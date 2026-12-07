// 0xA850C0: a pool node that can make copies of itself through its source
// interface. The interface is novtable, so only the final vtables are stored.
#include "neon.h"

struct __declspec(novtable) NodeSource {
    virtual void v00();
    virtual void v04();
    virtual void v08();
    virtual void v0C();
    virtual void v10();
    virtual void v14();
    virtual PoolNode* create(int a, int b) = 0;
};

struct FactoryNode : PoolNode, NodeSource {
    int tag; // +0x14
    FactoryNode(int a, int b, const FactoryNode& from) : PoolNode(a, b), tag(from.tag) {}
    virtual PoolNode* create(int a, int b);
};

PoolNode* FactoryNode::create(int a, int b)
{
    return new FactoryNode(a, b, *this);
}
