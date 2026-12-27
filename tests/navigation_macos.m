// Linked ONLY into the private click-test build of ferric-app. All events
// stay in this AppKit queue. Only the current process's Warp window is eligible.
#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <ImageIO/ImageIO.h>
#import <QuartzCore/CAMetalLayer.h>
#import <unistd.h>
#import <sys/mount.h>
#import <sys/stat.h>
#import <string.h>
#import <stdlib.h>
#import <math.h>

// Our vendored WarpWindow can preserve the requested size during a drag.
// A small virtual display may constrain the initial window below 720 pt.
@protocol FixedFrameDuringDrag
- (void)setSuppressFrameConstraintsDuringDrag:(BOOL)value;
@end

typedef NS_ENUM(int, Stage) {
    StepHome, StepDocuments, StepWorkshop, StepSelection, StepDetails, StepCloseDetails,
    StepBack, StepForward, StepUp, StepPicker, StepVolume, StepPortfolio, StepDiskSelection, StepDiskUp, StepPickerAgain
};
static const char *const names[] = {
    "home", "documents", "folder", "selection", "details", "close-details",
    "back", "forward", "up", "drives", "volume", "portfolio", "disk-selection", "disk-up", "picker-again"
};

static Stage stage;
static NSWindow *window;
static SCContentFilter *filter;
static id monitor;
static SCStreamConfiguration *configuration;
static NSInteger number;
static int folderRow, attempts, matches, clicks, delivered;
static NSPoint destination;
static NSData *documentsAddress, *folderAddress, *pickerAddress, *volumeAddress;
static NSSize frameSize;
static NSRect content;
static size_t width, height;
static int rail, navX, tintX, homeY, documentsY, drivesY;

static void fail(const char *reason) __attribute__((noreturn));
static void fail(const char *reason) {
    fprintf(stderr, "Navigation failed at %s (%s), pairs %d, events %d\n",
            names[stage], reason, clicks, delivered);
    _exit(70);
}

// Only a single private HFS+ image may accompany the startup disk. Recheck
// every frame and mouse pair, including its filesystem ID and device number.
static void checkVolume(void) {
    static fsid_t identity;
    static BOOL registered;
    const char *path = getenv("FERRIC_PRIVATE_DISK");
    const char *device = getenv("FERRIC_PRIVATE_DEVICE");
    const char *prefix = "/Volumes/Ferric-";
    if (!path || !device || strncmp(path, prefix, strlen(prefix)) ||
        strlen(path + strlen(prefix)) != 16 ||
        strspn(path + strlen(prefix), "0123456789abcdef") != 16) fail("invalid disk");
    struct statfs table[128];
    int n = getfsstat(table, sizeof(table), MNT_NOWAIT);
    if (n < 1 || n >= 128) fail("incomplete mounts");
    BOOL seen = NO;
    for (int i = 0; i < n; ++i) {
        const char *name = table[i].f_mntonname;
        if (!memchr(name, 0, sizeof(table[i].f_mntonname))) fail("invalid mount name");
        const char *data = "/System/Volumes/Data/Volumes/";
        if (!strncmp(name, data, strlen(data))) name += strlen("/System/Volumes/Data");
        if (strncmp(name, "/Volumes/", strlen("/Volumes/"))) continue;
        if (seen || strcmp(name, path) ||
            strncmp(table[i].f_fstypename, "hfs", sizeof(table[i].f_fstypename)) ||
            (table[i].f_flags & (MNT_LOCAL | MNT_RDONLY | MNT_DONTBROWSE | MNT_AUTOMOUNTED))
                != (MNT_LOCAL | MNT_RDONLY)) fail("unexpected mounted volume");
        if (registered && memcmp(&identity, &table[i].f_fsid, sizeof(identity)))
            fail("volume identity changed");
        identity = table[i].f_fsid;
        registered = seen = YES;
    }
    struct stat info;
    if (!seen || lstat(path, &info) || !S_ISDIR(info.st_mode) ||
        (uint32_t)info.st_dev != (uint32_t)strtoull(device, NULL, 10)) fail("volume device changed");
}

static void later(int milliseconds, dispatch_block_t callback) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, milliseconds * NSEC_PER_MSEC),
                   dispatch_get_main_queue(), callback);
}

static BOOL ownsWindow(void) {
    return window && window.visible && !window.miniaturized && window.windowNumber == number
        && [NSApp windowWithWindowNumber:number] == window
        && [window.contentView isKindOfClass:NSClassFromString(@"WarpHostView")]
        && [window.contentView.layer isKindOfClass:[CAMetalLayer class]];
}

static NSRect client(void) {
    NSView *view = window.contentView;
    return [view convertRect:view.bounds toView:nil];
}

static void validateLayout(void) {
    if (!ownsWindow() || window.attachedSheet || !NSEqualSizes(window.frame.size, frameSize) ||
        !NSEqualRects(client(), content)) fail("window changed during navigation");
}

static void post(NSEventType type, NSPoint point) {
    validateLayout();
    NSEvent *event = [NSEvent mouseEventWithType:type location:point modifierFlags:0
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:number context:nil
        eventNumber:clicks clickCount:(type == NSEventTypeMouseMoved ? 0 : 1)
        pressure:(type == NSEventTypeLeftMouseDown ? 1.0 : 0.0)];
    if (!event || event.window != window) fail("mouse event");
    [NSApp postEvent:event atStart:NO];
}

static void capture(void);
static void click(CGFloat x, CGFloat y) {
    if (!ownsWindow() || delivered != 2 * clicks) fail("wrong window or incomplete click");
    checkVolume();
    ++clicks;
    ++stage;
    attempts = matches = 0;
    destination = NSMakePoint(x + NSMinX(content), NSMaxY(content) - y);
    if (!NSPointInRect(destination, content)) fail("click outside the view");
    post(NSEventTypeMouseMoved, destination);
    post(NSEventTypeLeftMouseDown, destination);
    later(50, ^{
        if (!ownsWindow()) fail("lost window during click");
        checkVolume();
        post(NSEventTypeLeftMouseUp, destination);
        post(NSEventTypeMouseMoved, NSMakePoint(NSMinX(content) + 211, NSMaxY(content) - 140));
        later(250, ^{ capture(); });
    });
}

// Sample the application in logical points, independent of Retina scale. Only
// this in-memory comparison uses sRGB conversion. Save the original CGImage.
static NSData *pixels(CGImageRef frame) {
    if (CGImageGetWidth(frame) != configuration.width ||
        CGImageGetHeight(frame) != configuration.height) fail("unexpected dimensions");
    NSMutableData *data = [NSMutableData dataWithLength:width * height * 4];
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(data.mutableBytes, width, height, 8, width * 4,
        colors, kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(colors);
    if (!ctx) fail("bitmap");
    // The PNG contains the full window. Place the content view at the origin
    // for the checks, allowing for the native non-client area on this host.
    CGContextDrawImage(ctx, CGRectMake(-NSMinX(content), -NSMinY(content),
                                    frameSize.width, frameSize.height), frame);
    CGContextRelease(ctx);
    return data;
}

static BOOL tinted(const uint8_t *p, int x, int y) {
    int count = 0;
    for (int i = y - 4; i <= y + 4; ++i) {
        for (int j = x - 4; j <= x + 4; ++j) {
            const uint8_t *v = p + (i * width + j) * 4;
            if (v[0] > 175 && v[1] > 210 && v[1] - v[0] >= 13 && v[2] > 205) ++count;
        }
    }
    return count >= 65;
}

static BOOL row(const uint8_t *p, int index, BOOL container) {
    // A drive/folder glyph uses the green accent. Files use neutral gray.
    int accent = 0, ink = 0;
    for (int y = 195 + 37 * index; y < 226 + 37 * index; ++y) {
        for (int x = rail + 22; x < rail + 54; ++x) {
            const uint8_t *v = p + (y * width + x) * 4;
            if (v[1] - v[0] > 40 && v[0] < 150) ++accent;
            if (v[0] < 170 && v[1] < 190 && v[2] < 200) ++ink;
        }
    }
    return container ? accent >= 6 : (accent < 6 && ink >= 6);
}

static BOOL panel(const uint8_t *p) {
    int accent = 0;
    for (int y = 187; y < 295; ++y) {
        for (int x = (int)width - 158; x < (int)width - 74; ++x) {
            const uint8_t *v = p + (y * width + x) * 4;
            if (v[1] - v[0] > 40 && v[0] < 150) ++accent;
        }
    }
    return accent >= 25;
}

static NSData *address(const uint8_t *p) {
    NSMutableData *result = [NSMutableData dataWithCapacity:300 * 24];
    // Binary ink mask disregards subpixel color changes and hover backgrounds.
    for (int y = 60; y < 84; ++y) {
        for (int x = 202; x < 502; ++x) {
            uint8_t mark = p[(y * width + x) * 4] < 170;
            [result appendBytes:&mark length:1];
        }
    }
    return result;
}

static BOOL expected(const uint8_t *p, NSData *a) {
    BOOL doc = tinted(p, tintX, documentsY);
    BOOL disk = tinted(p, tintX, drivesY);
    BOOL selected = tinted(p, 450, 211);
    switch (stage) {
        case StepHome: return tinted(p, tintX, homeY) && !doc && !disk;
        case StepDocuments: return doc && row(p, 0, YES);
        case StepWorkshop: return doc && row(p, 0, NO) && row(p, 2, NO)
            && !selected && ![documentsAddress isEqual:a];
        case StepSelection: return selected && [folderAddress isEqual:a];
        case StepDetails: return selected && [folderAddress isEqual:a] && panel(p);
        case StepCloseDetails: return selected && [folderAddress isEqual:a] && !panel(p);
        case StepBack: case StepUp: return doc && row(p, 0, YES) && [documentsAddress isEqual:a];
        case StepForward: return doc && row(p, 2, NO) && [folderAddress isEqual:a];
        case StepPicker: return disk && row(p, 0, YES) && row(p, 1, YES) && !row(p, 2, YES);
        case StepVolume: return disk && row(p, folderRow, YES) && ![pickerAddress isEqual:a];
        case StepPortfolio: return disk && row(p, 0, NO) && !selected && ![volumeAddress isEqual:a];
        case StepDiskSelection: return disk && row(p, 0, NO) && selected;
        case StepDiskUp: return disk && row(p, folderRow, YES) && [volumeAddress isEqual:a];
        case StepPickerAgain: return disk && row(p, 1, YES) && !row(p, 2, YES) && [pickerAddress isEqual:a];
    }
    return NO;
}

static void saveFrame(CGImageRef image) {
    NSMutableData *png = [NSMutableData data];
    CGImageDestinationRef file = CGImageDestinationCreateWithData(
        (__bridge CFMutableDataRef)png, CFSTR("public.png"), 1, NULL);
    if (!file) fail("PNG encoder");
    CGImageDestinationAddImage(file, image, NULL);
    BOOL ok = CGImageDestinationFinalize(file);
    CFRelease(file);
    NSString *path = [NSString stringWithFormat:@"macos-%s.png", names[stage]];
    if (!ok || ![png writeToFile:path options:NSDataWritingWithoutOverwriting error:NULL])
        fail("PNG output");
}

static void inspect(CGImageRef image) {
    checkVolume();
    validateLayout();
    NSData *data = pixels(image);
    const uint8_t *p = data.bytes;
    NSData *a = address(p);
    BOOL ok = delivered == 2 * clicks && expected(p, a);
    matches = ok ? matches + 1 : 0;
    if (matches < 2) {
        if (++attempts >= 32) {
            fprintf(stderr, "Probe flags %d %d %d %d %d %d %d %d\n",
                tinted(p, tintX, homeY), tinted(p, tintX, documentsY), tinted(p, tintX, drivesY),
                row(p, 0, YES), row(p, 0, NO), row(p, 2, NO), tinted(p, 450, 211), panel(p));
            fail("two matching frames required");
        }
        later(120, ^{ capture(); });
        return;
    }
    fprintf(stderr, "Verified native macOS state %s\n", names[stage]);
    switch (stage) {
        case StepHome: saveFrame(image); click(navX, documentsY); break;
        case StepDocuments: documentsAddress = a; saveFrame(image); click(440, 211); break;
        case StepWorkshop: folderAddress = a; saveFrame(image); click(440, 211); break;
        case StepSelection: saveFrame(image); click(width - 60, 124); break;
        case StepDetails: saveFrame(image); click(width - 60, 124); break;
        case StepCloseDetails: click(68, 72); break;
        case StepBack: click(104, 72); break;
        case StepForward: click(140, 72); break;
        case StepUp: click(navX, drivesY); break;
        case StepPicker: pickerAddress = a; saveFrame(image); click(440, 248); break;
        case StepVolume: volumeAddress = a; saveFrame(image); click(440, 211 + 37 * folderRow); break;
        case StepPortfolio: saveFrame(image); click(440, 211); break;
        case StepDiskSelection: saveFrame(image); click(140, 72); break;
        case StepDiskUp: click(140, 72); break;
        case StepPickerAgain:
            if (clicks != 14 || delivered != 28) fail("event count");
            fprintf(stderr, "PASS. 14 native clicks, 28 mouse events, 15 states, 9 screenshots.\n");
            [NSEvent removeMonitor:monitor];
            [window performClose:nil];
            break;
    }
}

static void capture(void) {
    checkVolume();
    validateLayout();
    [SCScreenshotManager captureImageWithFilter:filter configuration:configuration
        completionHandler:^(CGImageRef image, NSError *error) {
            CGImageRef held = error || !image ? NULL : CGImageRetain(image);
            dispatch_async(dispatch_get_main_queue(), ^{
                if (!held) fail("window snapshot");
                inspect(held);
                CGImageRelease(held);
            });
        }];
}

static void observe(void) {
    if (!ownsWindow()) fail("missing window");
    [SCShareableContent getCurrentProcessShareableContentWithCompletionHandler:
        ^(SCShareableContent *shareable, NSError *error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (error || !ownsWindow()) fail("current process");
                SCWindow *own = nil;
                for (SCWindow *item in shareable.windows) {
                    if (item.windowID == (CGWindowID)number) own = item;
                }
                if (!own || (own.owningApplication && own.owningApplication.processID != getpid()))
                    fail("window identity");
                filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:own];
                configuration = [SCStreamConfiguration new];
                CGFloat scale = filter.pointPixelScale;
                if (scale != 1 && scale != 2) fail("backing scale");
                frameSize = window.frame.size;
                content = client();
                fprintf(stderr, "Window %.0f %.0f view %.0f %.0f %.0f %.0f scale %.0f\n",
                    frameSize.width, frameSize.height, content.origin.x, content.origin.y,
                    content.size.width, content.size.height, scale);
                if (frameSize.width > 1440 || frameSize.height > 1000 ||
                    content.size.width < 900 || content.size.height < 600 ||
                    !NSContainsRect(NSMakeRect(0, 0, frameSize.width, frameSize.height), content))
                    fail("unsupported content bounds");
                width = (size_t)content.size.width;
                height = (size_t)content.size.height;
                // Layout::new uses an icon rail below 690 points in height.
                BOOL wide = height >= 690;
                rail = wide ? 216 : 60;
                navX = wide ? 96 : 32;
                tintX = wide ? 157 : 45;
                homeY = wide ? 181 : 173;
                documentsY = wide ? 342 : 281;
                drivesY = wide ? 539 : 425;
                configuration.width = (size_t)round(frameSize.width * scale);
                configuration.height = (size_t)round(frameSize.height * scale);
                configuration.showsCursor = NO;
                configuration.ignoreShadowsSingleWindow = YES;
                configuration.ignoreGlobalClipSingleWindow = YES;
                configuration.includeChildWindows = NO;
                configuration.captureResolution = SCCaptureResolutionBest;
                capture();
            });
        }];
}

static void prepare(void);

static void begin(void) {
    for (NSWindow *candidate in NSApp.windows) {
        if (!candidate.visible ||
            ![candidate.contentView isKindOfClass:NSClassFromString(@"WarpHostView")]) continue;
        if (window) fail("ambiguous window");
        window = candidate;
        number = window.windowNumber;
    }
    if (!window) {
        if (++attempts == 150) fail("no application window");
        later(100, ^{ begin(); });
        return;
    }
    if (!ownsWindow()) fail("unexpected host view");
    // Let the initial bounds requested by WarpUI settle before resizing.
    later(700, ^{ prepare(); });
}

static void prepare(void) {
    if (!ownsWindow()) fail("unexpected host view");
    NSRect frame = window.frame;
    frame.size = NSMakeSize(1120, 720);
    [window setFrame:frame display:YES];
    [window center];
    if (!NSEqualSizes(window.frame.size, frame.size) &&
        [window respondsToSelector:@selector(setSuppressFrameConstraintsDuringDrag:)]) {
        id<FixedFrameDuringDrag> host = (id<FixedFrameDuringDrag>)window;
        [host setSuppressFrameConstraintsDuringDrag:YES];
        @try {
            [window setFrame:frame display:YES];
            [window center];
        } @finally {
            [host setSuppressFrameConstraintsDuringDrag:NO];
        }
    }
    [NSApp activate];
    [window makeKeyAndOrderFront:nil];
    // Observe only our own queue. Do not swallow, reroute or synthesize a
    // typed action. AppKit and the normal WarpUI hit targets handle the pair.
    monitor = [NSEvent addLocalMonitorForEventsMatchingMask:
        (NSEventMaskLeftMouseDown | NSEventMaskLeftMouseUp) handler:^NSEvent *(NSEvent *event) {
            BOOL down = event.type == NSEventTypeLeftMouseDown;
            if (event.window != window || !NSEqualPoints(event.locationInWindow, destination) ||
                down != (delivered % 2 == 0) || delivered >= 2 * clicks) fail("unexpected input");
            ++delivered;
            return event;
        }];
    if (!monitor) fail("local monitor");
    attempts = 0;
    later(750, ^{ observe(); });
}

// Linked with cargo rustc into a separate target directory, never the release
// being measured. Defer all AppKit work until the application's own event loop.
__attribute__((constructor)) static void scheduleNavigation(void) {
    const char *value = getenv("FERRIC_PRIVATE_TEST_ROW");
    if (!value || value[0] < '0' || value[0] > '9' || value[1] != '\0') _exit(71);
    folderRow = value[0] - '0';
    dispatch_async(dispatch_get_main_queue(), ^{
        @autoreleasepool { begin(); }
    });
}
