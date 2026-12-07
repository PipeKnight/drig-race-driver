// 0x00AC6FB0: allocates and constructs a channel scene node.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

SceneNodeBase* create_channel_node(int type, int parent)
{
    return new ChannelNode(type, parent);
}
