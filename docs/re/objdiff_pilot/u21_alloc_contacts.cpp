// Contact slot array: allocates count 16-byte-aligned slots from the heap and constructs each one.
//
// DRIG objdiff pilot unit u21: original grid.exe 0x00B19E20. Written from the
// verified behaviour (Rust port: grid-world contact_groups.rs EMPTY_CONTACT), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 91.05% (loop test placement and two registers differ).
#include "pilot.h"
#include <new>
Contact* alloc_contacts(unsigned count, ContactHeap& heap)
{
    Contact* p = (Contact*)heap.impl->alloc(count * sizeof(Contact), 16);
    Contact* q = p;
    for (unsigned i = count; i; --i, ++q) new (q) Contact;
    return p;
}
