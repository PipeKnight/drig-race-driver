// 0x00A765F0: sets the current directory, keeping a trailing slash.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

int FileSystem::change_dir(const char* path, int)
{
    ScopedLock guard(&lock);
    NameString* dir = &current_dir;
    int result = normalize(path, dir, false);
    if (result)
        return result;
    char* text = current_dir.text;
    if (text[neon_strlen(text) - 1] != '/')
        str_append(dir->text, "/", dir->capacity);
    return 0;
}
