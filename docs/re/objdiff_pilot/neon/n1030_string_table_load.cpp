// 0xB84780: StringTable::load takes its string block and offset table from the chunks under the
// cursor: tag 0x7252221D holds the characters, 0x7252221E the offsets (four bytes each).
#include "b1C.h"

void StringTable::load(ChunkCursor cursor)
{
    do {
        switch (cursor.tag) {
        case 0x7252221D:
            base = (const char*)cursor.data();
            break;
        case 0x7252221E:
            count = cursor.length >> 2;
            offsets = (unsigned*)cursor.data();
            break;
        }
    } while (cursor.next());
}
