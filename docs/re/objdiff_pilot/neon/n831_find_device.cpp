// 0x00A760A0: finds the next device (after the given one, or from the start of the pattern's
// list) whose name begins with the pattern's name.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

FileDevice* __stdcall find_device(FileDevice* after, FileDevice* pattern)
{
    FileDevice* device = after ? after->next : pattern->next;
    for (; device; device = device->next) {
        if (neon_strncmp(pattern->name, device->name, neon_strlen(pattern->name)) == 0)
            return device;
    }
    return 0;
}
