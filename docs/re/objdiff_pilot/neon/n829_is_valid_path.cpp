// 0x00A75F60: checks a path for characters a file name may not contain; with wildcards
// allowed, a wildcard may still not appear before a directory separator.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

bool __stdcall is_valid_path(const char* path, bool allow_wildcards)
{
    if (!neon_strlen(path))
        return false;
    if (strpbrk(path, allow_wildcards ? "(<>|:)" : "(<>\\|:?*)!"))
        return false;
    if (allow_wildcards) {
        const char* wildcard = strpbrk(path, "?*!\\");
        if (wildcard && strchr(wildcard, '/'))
            return false;
    }
    return true;
}
