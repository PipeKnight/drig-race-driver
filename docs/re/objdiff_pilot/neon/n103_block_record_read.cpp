// 0x00A65880: decodes the record field by field from a 128-byte block, stopping at the first
// field that does not fit.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"
void BlockRecord::read(const void* block)
{
    unsigned pos = 0;
    int word;
    if (!read_block(block, 0x80, pos, &pos, &word, 4))
        return;
    id = word;
    if (!read_block(block, 0x80, pos, &pos, &word, 1))
        return;
    kind = (char)word;
    if (!read_block(block, 0x80, pos, &pos, &word, 4))
        return;
    a = word;
    if (!read_block(block, 0x80, pos, &pos, &word, 4))
        return;
    b = word;
    if (!read_block(block, 0x80, pos, &pos, &word, 4))
        return;
    c = word;
    __int64 wide;
    if (!read_block(block, 0x80, pos, &pos, &wide, 8))
        return;
    time0 = wide;
    if (!read_block(block, 0x80, pos, &pos, &wide, 8))
        return;
    time1 = wide;
    if (!read_block(block, 0x80, pos, &pos, name, sizeof(name)))
        return;
    read_block(block, 0x80, pos, &pos, &tail, sizeof(tail));
}
