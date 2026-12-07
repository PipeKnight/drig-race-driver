// 0x00AD9CE0: updates every member of the group inside a counting scope and returns the
// scope's count.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (97.77%): the member pointer is loaded into eax and copied to ecx for the call.
#define _SECURE_SCL 0
#include <vector>

// A per-thread counting scope; the count starts at zero.
struct CountScope {
    int count;
    int link;
    CountScope();                    // 0xA94820
    ~CountScope();                   // 0xA948B0
};

struct GroupMember {
    void update(void* arg);          // 0xB7C2C0
};

// A counted reference to a member.
struct MemberRef {
    GroupMember* ptr;
    GroupMember* operator->() const { return ptr; }
};

struct MemberGroup {
    char pad0[0x10];
    std::vector<void*> items;        // +0x10
    char pad20[0x10];
    std::vector<GroupMember*> members; // +0x30
    int update_all(void* arg);
};

int MemberGroup::update_all(void* arg)
{
    CountScope scope;
    unsigned count = items.size();
    for (unsigned i = 0; i < count; ++i)
        members[i]->update(arg);
    return scope.count;
}
