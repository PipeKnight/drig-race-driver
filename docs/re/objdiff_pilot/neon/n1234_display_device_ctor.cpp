// 0x00A9C690: display device constructor: clears the mode list, the saved desktop mode and the
// window state. Field names past the mode list are placeholders by position.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

DisplayDevice::DisplayDevice(void* owner) : DeviceBase(owner)
{
    mode_list = 0;
    mode_count = 0;
    mode_capacity = 0;
    fullscreen = false;
    width = 0;
    height = 0;
    active = false;
    minimised = false;
    window = 0;
    x = 0;
    y = 0;
    memset(desktop_mode, 0, sizeof desktop_mode);
}
