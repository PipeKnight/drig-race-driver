// 0x00AD9E60: appends a device to the list unless the list is at capacity.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <list>
#include "b1B.h"

struct SimDevice;

struct DeviceList {
    typedef std::list<SimDevice*, HeapAllocator<SimDevice*> > List;
    int pad0;
    List devices;                    // +0x04
    int pad18;
    unsigned capacity;               // +0x1C
    int add(SimDevice* device);
};

int DeviceList::add(SimDevice* device)
{
    if (devices.size() < capacity) {
        devices.insert(devices.end(), device);
        return 0;
    }
    return neon_error(0x58, "Device list already full");
}
