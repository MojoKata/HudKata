// A display that exists only in software, for the round's checks with two displays (CoreGraphics'
// private CGVirtualDisplay, which HudKata itself never uses).
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
/// Makes one `w` x `h` points; its display id, or 0.
CGDirectDisplayID HKMakeVirtualDisplay(unsigned w, unsigned h);
/// Puts display `d`'s top left at (x, y), in global coordinates (y down).
int HKPlaceDisplay(CGDirectDisplayID d, int x, int y);
