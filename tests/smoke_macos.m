// Native CI observer. Use only on an isolated macOS desktop with the trusted release.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Metal/Metal.h>
#import <dispatch/dispatch.h>

static int validateMetal(NSURL *url) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (!device) return 10;
    id<MTLLibrary> library = [device newLibraryWithURL:url error:NULL];
    if (!library) return 11;
    NSDictionary<NSString *, NSNumber *> *expected = @{
        @"rect_vertex_shader": @(MTLFunctionTypeVertex),
        @"glyph_vertex_shader": @(MTLFunctionTypeVertex),
        @"rect_fragment_shader": @(MTLFunctionTypeFragment),
        @"glyph_fragment_shader": @(MTLFunctionTypeFragment),
        @"image_fragment_shader": @(MTLFunctionTypeFragment)
    };
    for (NSString *name in expected) {
        id<MTLFunction> function = [library newFunctionWithName:name];
        if (!function || function.functionType != expected[name].unsignedIntegerValue) return 12;
    }
    return 0;
}

// WindowServer has no PID selector. Read owner first and never access titles or imagery.
static CGWindowID visibleWindow(pid_t pid, CGRect *bounds) {
    CGWindowListOption options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    NSArray *rows = CFBridgingRelease(CGWindowListCopyWindowInfo(options, kCGNullWindowID));
    for (NSDictionary *row in rows) {
        if ([row[(__bridge NSString *)kCGWindowOwnerPID] intValue] != pid) continue;
        NSNumber *layer = row[(__bridge NSString *)kCGWindowLayer];
        NSNumber *alpha = row[(__bridge NSString *)kCGWindowAlpha];
        NSDictionary *rect = row[(__bridge NSString *)kCGWindowBounds];
        if (layer && layer.integerValue == 0 && alpha.doubleValue > 0 && rect &&
            CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)rect, bounds) &&
            bounds->size.width >= 360 && bounds->size.height >= 240) {
            return [row[(__bridge NSString *)kCGWindowNumber] unsignedIntValue];
        }
    }
    return kCGNullWindowID;
}

static void pump(void) {
    @autoreleasepool {
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:0.1];
        [[NSRunLoop currentRunLoop] runUntilDate:deadline];
        // A command-line run loop may return immediately without input sources.
        [NSThread sleepUntilDate:deadline];
    }
}

static BOOL ownsApplication(NSTask *child, NSRunningApplication *application) {
    return child.running && application && !application.terminated &&
        child.processIdentifier == application.processIdentifier &&
        [application.executableURL.URLByResolvingSymlinksInPath.path isEqualToString:child.executableURL.path];
}

static int launch(NSURL *binary) {
    NSTask *child = [NSTask new];
    child.executableURL = binary;
    child.standardInput = child.standardOutput = child.standardError = [NSFileHandle fileHandleWithNullDevice];
    if (![child launchAndReturnError:NULL]) return 20;
    // If the main thread blocks in WindowServer, stop only the owned task before
    // the outer timeout. NSTask.terminate has no effect on an already exited task.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 38 * NSEC_PER_SEC),
                   dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        [child terminate];
    });
    const pid_t pid = child.processIdentifier;
    NSRunningApplication *application = nil;
    CGWindowID previous = kCGNullWindowID;
    CGRect prior = CGRectZero;
    BOOL stable = NO;
    @try {
        for (int i = 0; i < 200 && child.running; ++i) {
            pump();
            if (!child.running) break;
            application = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
            if (!ownsApplication(child, application) || !application.finishedLaunching) {
                previous = kCGNullWindowID;
                continue;
            }
            CGRect area = CGRectZero;
            CGWindowID window = visibleWindow(pid, &area);
            if (window && window == previous && CGRectEqualToRect(area, prior)) {
                stable = YES;
                break;
            }
            previous = window;
            prior = area;
        }
        if (!stable || !ownsApplication(child, application)) return 21;
        if (![application terminate]) return 22;
        for (int i = 0; i < 100 && child.running; ++i) pump();
        if (child.running || child.terminationReason != NSTaskTerminationReasonExit ||
            child.terminationStatus != 0) return 23;
        return 0;
    } @finally {
        // Cleanup only on a failure. A signal is never accepted as a normal close.
        if (child.running) {
            [child terminate];
            for (int i = 0; i < 20 && child.running; ++i) pump();
            if (ownsApplication(child, application)) {
                [application forceTerminate];
                for (int i = 0; i < 20 && child.running; ++i) pump();
            }
        }
    }
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 3) return 1;
        NSURL *binary = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        NSURL *library = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[2]]];
        NSTimeInterval began = NSProcessInfo.processInfo.systemUptime;
        int status = validateMetal(library);
        if (status) return status;
        // Leave room for the owned-task watchdog before the outer timeout.
        if (NSProcessInfo.processInfo.systemUptime - began > 25) return 13;
        return launch(binary);
    }
}
