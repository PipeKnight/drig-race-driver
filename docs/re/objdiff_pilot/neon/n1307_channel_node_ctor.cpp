// 0x00AC6330: constructs a channel scene node: no reference and two empty arrays on the animation heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

ChannelNode::ChannelNode(int type, int parent)
    : Animation(type, parent), ref(0), values(g_anim_heap, 4), bytes(g_anim_heap, 1)
{
}
