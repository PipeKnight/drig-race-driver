// 0x00A66A50, 0x00A66B30: text file writer: open for writing, and its deleting destructor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"

bool FileWriter::open(const char* path)
{
    bool ok = false;
    if (path) {
        if (close()) {
            file = fopen(path, "w");
            ok = file != 0;
        }
    }
    return ok;
}

FileWriter::~FileWriter()
{
    if (file) {
        fclose(file);
        file = 0;
    }
}
