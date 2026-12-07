// 0x00A65BF0: LibTomCrypt find_hash: index of the registered hash with the given name, or -1.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"
int find_hash(const char* name)
{
    int x;
    for (x = 0; x < TAB_SIZE; x++) {
        if (hash_descriptor[x].name != NULL && strcmp(hash_descriptor[x].name, name) == 0)
            return x;
    }
    return -1;
}
