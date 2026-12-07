// 0x00ADA2D0: binds a device and axis by name; reports unknown names unless they are the
// "unmapped" placeholder.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (93.70%): the original frame reuses the flag and device slots for the axis slot and kind.
#include "b1B.h"

int InputBinding::bind(const char* device, const char* axis)
{
    int axis_slot;
    int axis_kind;
    CountScope scope;
    bool on_registry0 = false;
    if (device)
        on_registry0 = registry0_flag(device);
    classify(&axis_slot, &axis_kind, axis, on_registry0);
    if (!device && str_compare(axis, g_unmapped_name))
        return neon_error(0x58, "Unrecognised device name %s", device);
    if (axis_slot == -1 && str_compare(axis, g_unmapped_name))
        return neon_error(0x58, "Unrecognised axis name %s", axis);
    str_copy(info->device_name, device, 0x40);
    kind = axis_kind;
    slot = axis_slot;
    flag = on_registry0;
    return scope.count;
}
