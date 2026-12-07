// 0xB84800: ChunkCursor::next steps over the current chunk and reads the next chunk's tag and
// length in the file's byte order; false once the parent's bytes are used up.
#define B2G_CHUNKS
#include "b2G.h"

bool ChunkCursor::next()
{
    int end = length + data_start;
    if (end - consumed >= size)
        return false;
    stream.sync();
    stream.seek(end);
    StreamReader reader(&stream);
    reader.read(&tag);
    reader.read(&length);
    data_start = stream.position();
    return true;
}
