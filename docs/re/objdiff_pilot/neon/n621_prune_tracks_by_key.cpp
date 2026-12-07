// 0x00A6F3A0: for every node of a group, removes each track whose (type, name without its "[...]"
// suffix) pair is not in the keep list, inside the node's edit bracket. The interfaces are as in
// n620 (0xA6F200).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"
#include <malloc.h>
#include <string.h>

int __stdcall neon_strcmp(const char* a, const char* b);       // 0xA66720
bool __stdcall str_copy(char* to, const char* from, int size); // 0xA66940

class MemberList {
public:
    virtual void v00();
    virtual unsigned count();                       // +0x04
    virtual AnimName name(unsigned index);          // +0x08
    virtual int type(unsigned index);               // +0x0C
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1c();
    virtual void v20(); virtual void v24(); virtual void v28(); virtual void v2c();
    virtual void v30(); virtual void v34(); virtual void v38(); virtual void v3c();
    virtual void remove(unsigned index);            // +0x40
};
class GroupNode {
public:
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1c();
    virtual void v20();
    virtual void get_members(MemberList** out);     // +0x24
    virtual void release(MemberList* list);         // +0x28
    virtual void begin_edit(MemberList* list);      // +0x2C
    virtual void end_edit(MemberList* list);        // +0x30
};
struct NodeGroup {
    unsigned count();                               // 0xAC3D60
    GroupNode* node(unsigned index);                // 0xAC3D70
};

void prune_tracks_by_key(NodeGroup* group, const int* keep_types, const char* const* keep_names,
                         unsigned keep_count)
{
    for (unsigned i = 0; i < group->count(); ++i) {
        GroupNode* node = group->node(i);
        MemberList* tracks;
        node->get_members(&tracks);
        node->begin_edit(tracks);
        for (unsigned j = 0; j < tracks->count(); ++j) {
            int type = tracks->type(j);
            AnimName name = tracks->name(j);
            unsigned length = neon_strlen(name.c_str());
            char* base = static_cast<char*>(_alloca(length + 1));
            str_copy(base, name.c_str(), length + 1);
            base[length] = 0;
            char* suffix = strrchr(base, '[');
            if (suffix)
                *suffix = 0;
            bool drop = true;
            for (unsigned k = 0; k < keep_count; ++k)
                if (keep_types[k] == type && neon_strcmp(keep_names[k], base) == 0)
                    drop = false;
            if (drop) {
                tracks->remove(j);
                --j;
            }
        }
        node->end_edit(tracks);
        node->release(tracks);
    }
}
