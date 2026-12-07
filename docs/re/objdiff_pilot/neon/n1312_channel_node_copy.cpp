// 0x00AC6F40: copies a channel node: the common node copy, then the reference and flag, twice over.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (85%): the original recomputes the target reference address per step; this build keeps it in a register.
#include "b3C.h"

int ChannelNode::copy_to(ChannelNode* target, CopyContext* context)
{
    int result = copy_base(target, context);
    if (result)
        return result;
    context->resolve(reinterpret_cast<int>(target), reinterpret_cast<int>(ref), &target->ref);
    target->flag28 = flag28 != 0;
    return copy_once(target, context);
}
