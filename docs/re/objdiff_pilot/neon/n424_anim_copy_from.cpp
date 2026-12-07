// 0x00B354F0: copies an animation from a source in four steps and stops at the first error.
// The data step (0xB84A90) runs twice with the same arguments.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

int Animation::copy_from(int source, int flags)
{
    int result = node_copy_setup(source, flags);
    if (result)
        return result;
    result = copy_component(source, flags);
    if (result)
        return result;
    result = copy_data(source, flags);
    if (result)
        return result;
    return copy_data(source, flags);
}
