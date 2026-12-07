// 0xB5A8E0: stop the held object; error 0x23 when there is none or it refuses.
#include "neon.h"

int ComHolder::stop()
{
    if (object) {
        int result = object->stop();
        if (result == 0 || result == 1) {
            active = false;
            return 0;
        }
    }
    active = false;
    return neon_fail(0x23);
}
