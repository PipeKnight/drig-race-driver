// 0x00AB1170: RequestClient destructor: flushes the pending requests, then the members go.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"

RequestClient::~RequestClient()
{
    flush(-1);
}
