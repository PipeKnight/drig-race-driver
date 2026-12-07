// 0xA97E90: fills a range of path entries with one value (a std::fill over 0x110-byte
// elements). Each element is a fixed-capacity path string (the text is copied through
// 0xA66940 and the inline buffer byte by byte) followed by one int.
// Called twice from 0xA98130.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include "neon.h"

void __stdcall str_copy(char* dst, const char* src, int capacity);   // 0xA66940

struct PathString {
    int capacity;
    char* text;
    char storage[0x104];
    PathString& operator=(const PathString& o)
    {
        str_copy(text, o.text, capacity);
        for (int i = 0; i < 0x104; ++i)
            storage[i] = o.storage[i];
        return *this;
    }
};

struct PathEntry {
    PathString path;
    int tag;
};

void fill_entries(PathEntry* first, PathEntry* last, const PathEntry& value)
{
    for (; first != last; ++first)
        *first = value;
}
