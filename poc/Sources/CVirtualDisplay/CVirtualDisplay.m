#import "CVirtualDisplay.h"
@interface CGVirtualDisplayDescriptor : NSObject
@property (retain) dispatch_queue_t queue;
@property (retain) NSString *name;
@property unsigned int maxPixelsWide, maxPixelsHigh;
@property CGSize sizeInMillimeters;
@property unsigned int productID, vendorID, serialNum;
@end
@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned int)w height:(unsigned int)h refreshRate:(double)r;
@end
@interface CGVirtualDisplaySettings : NSObject
@property (retain) NSArray *modes;
@property unsigned int hiDPI;
@end
@interface CGVirtualDisplay : NSObject
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)d;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)s;
@property (readonly) CGDirectDisplayID displayID;
@end
static NSMutableArray *kept;
CGDirectDisplayID HKMakeVirtualDisplay(unsigned w, unsigned h) {
    Class D = NSClassFromString(@"CGVirtualDisplayDescriptor"), S = NSClassFromString(@"CGVirtualDisplaySettings"),
          M = NSClassFromString(@"CGVirtualDisplayMode"), V = NSClassFromString(@"CGVirtualDisplay");
    if (!D || !S || !M || !V) return 0;
    CGVirtualDisplayDescriptor *d = [[D alloc] init];
    d.queue = dispatch_get_main_queue();
    d.name = @"HudKata round";
    d.maxPixelsWide = w; d.maxPixelsHigh = h;
    d.sizeInMillimeters = CGSizeMake(w * 0.25, h * 0.25);
    d.productID = 0x1234; d.vendorID = 0x3456; d.serialNum = 1;
    CGVirtualDisplay *v = [[V alloc] initWithDescriptor:d];
    if (!v) return 0;
    CGVirtualDisplaySettings *s = [[S alloc] init];
    s.hiDPI = 0;
    s.modes = @[[[M alloc] initWithWidth:w height:h refreshRate:60]];
    if (![v applySettings:s]) return 0;
    if (!kept) kept = [NSMutableArray array];
    [kept addObject:v];
    return v.displayID;
}
int HKPlaceDisplay(CGDirectDisplayID d, int x, int y) {
    CGDisplayConfigRef c;
    CGError e = CGBeginDisplayConfiguration(&c);
    if (e) return e;
    e = CGConfigureDisplayOrigin(c, d, x, y);
    if (e) { CGCancelDisplayConfiguration(c); return e; }
    return CGCompleteDisplayConfiguration(c, kCGConfigureForSession);
}
