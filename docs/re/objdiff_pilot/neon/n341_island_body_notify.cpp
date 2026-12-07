// 0x00B254D0: the island body tells every member about itself, iterating over a copy of the
// member set so that members may leave during the call. (b1C.h models the same class with
// its own tree, BodySet; this unit needs the library tree shape.)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include "neon.h"
#include <set>
#include <functional>

class IslandBody;

struct IslandMember : NeonObject {
    void on_body(IslandBody* body);  // 0xA7D840
};

class TaskBase {
public:
    virtual ~TaskBase();             // 0x40EF70
    int pad04[7];
};

class IslandBody : public TaskBase {
public:
    typedef std::set<NeonObject*, std::less<NeonObject*>, NeonAllocator<NeonObject*> > MemberSet;
    void notify_members();
    MemberSet members;               // +0x20
};

void IslandBody::notify_members()
{
    MemberSet copy(members);
    MemberSet::iterator end = copy.end();
    for (MemberSet::iterator it = copy.begin(); it != end; ++it)
        static_cast<IslandMember*>(*it)->on_body(this);
}
