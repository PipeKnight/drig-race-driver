// 0x00A76500: normalises a path and finds the next mount whose name prefixes it, cutting the
// prefix off; clears the path when no mount matches.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.19%): scratch registers in the empty-name temporary rotate one step (eax/ecx/edx phase).
#include "b2D.h"

FileMount* FileSystem::find_mount(FileMount* after, const char* path, NameString* out, bool allow_wildcards)
{
    if (normalize(path, out, allow_wildcards))
        return 0;
    for (FileMount* mount = after ? after->next : mounts; mount; mount = mount->next) {
        unsigned length = neon_strlen(mount->name);
        if (!neon_strncmp(mount->name, out->text, length)) {
            out->trim_front(length);
            return mount;
        }
    }
    *out = NameString("");
    return 0;
}
