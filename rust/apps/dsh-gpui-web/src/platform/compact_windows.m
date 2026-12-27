// While DSH uses the real pointer and keyboard, its main window becomes a
// small chat pinned at the top right of its display, above every app and on
// every Space; DSH's other windows hide. Control's end puts everything back
// and brings DSH in front.
//
// Frame changes run on the next pass of the main run loop: a resize makes
// GPUI draw the window, which must not happen inside a GPUI update. The
// window glides between its frames unless the person turned on Reduce
// motion.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

static const NSTimeInterval MORPH = 0.32;

// Move `window` to `frame`, then run `done`.
static void morph(NSWindow *window, NSRect frame, void (^done)(void)) {
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        [window setFrame:frame display:YES animate:NO];
        if (done) done();
        return;
    }
    [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
        context.duration = MORPH;
        context.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut];
        [[window animator] setFrame:frame display:YES];
    } completionHandler:done];
}

static NSHashTable<NSWindow *> *hidden;
static __weak NSWindow *mini;
static NSRect savedFrame;
static NSWindowLevel savedLevel;
static NSWindowCollectionBehavior savedBehavior;
// The window growing back, and what it grows back to. A new shrink in that
// time keeps these as the frame to return to.
static __weak NSWindow *growing;
static NSRect growFrame;
static NSWindowLevel growLevel;
static NSWindowCollectionBehavior growBehavior;

bool dsh_main_window_mini(void *view, double width, double height, double inset) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (!window || !window.visible || window.miniaturized
        || (window.styleMask & NSWindowStyleMaskFullScreen)) return false;
    NSHashTable<NSWindow *> *others = [NSHashTable weakObjectsHashTable];
    for (NSWindow *other in NSApp.windows) {
        if (other == window || [other isKindOfClass:[NSPanel class]] || !other.visible || other.miniaturized) continue;
        [others addObject:other];
    }
    for (NSWindow *other in others) [other orderOut:nil];
    hidden = others;
    mini = window;
    if (growing == window) {
        savedFrame = growFrame;
        savedLevel = growLevel;
        savedBehavior = growBehavior;
        growing = nil;
    } else {
        savedFrame = window.frame;
        savedLevel = window.level;
        savedBehavior = window.collectionBehavior;
    }
    NSRect area = (window.screen ?: NSScreen.mainScreen).visibleFrame;
    NSRect frame = NSMakeRect(NSMaxX(area) - width - inset, NSMaxY(area) - height - inset, width, height);
    dispatch_async(dispatch_get_main_queue(), ^{
        if (mini != window) return;
        window.level = NSFloatingWindowLevel;
        window.collectionBehavior = savedBehavior | NSWindowCollectionBehaviorCanJoinAllSpaces
            | NSWindowCollectionBehaviorFullScreenAuxiliary;
        [window orderFrontRegardless];
        morph(window, frame, nil);
    });
    return true;
}

// Bring DSH's windows back to their places in front of the app the agent
// used, and make DSH the active app.
void dsh_main_windows_show(void) {
    NSWindow *window = mini;
    NSHashTable<NSWindow *> *others = hidden;
    NSRect frame = savedFrame;
    NSWindowLevel level = savedLevel;
    NSWindowCollectionBehavior behavior = savedBehavior;
    mini = nil;
    hidden = nil;
    growing = window;
    growFrame = frame;
    growLevel = level;
    growBehavior = behavior;
    void (^finish)(void) = ^{
        if (mini) {
            // Control started again while the window grew back: the other
            // windows stay hidden and DSH stays out of the way.
            for (NSWindow *other in others) [hidden addObject:other];
            return;
        }
        if (growing == window) growing = nil;
        NSWindow *key = window;
        if (window) {
            window.level = level;
            window.collectionBehavior = behavior;
        }
        for (NSWindow *other in others) {
            [other orderFrontRegardless];
            if (!key) key = other;
        }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
        [key makeKeyAndOrderFront:nil];
    };
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!window) {
            finish();
            return;
        }
        // The window stays above other apps while it grows back, then takes
        // its own level again.
        window.ignoresMouseEvents = NO;
        morph(window, frame, finish);
    });
}

// The Live View pop-out floats above other apps. While the agent uses the
// real pointer, clicks pass through it to the window underneath.
void dsh_window_ignores_mouse(void *view, bool ignore) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (window && window.ignoresMouseEvents != ignore) window.ignoresMouseEvents = ignore;
}

// Whether the pointer is within `top` points of the window's top edge or
// `bottom` points of its bottom edge. Reads the pointer's screen position, so
// it answers while the window ignores mouse events.
bool dsh_window_pointer_in_bands(void *view, double top, double bottom) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (!window) return false;
    NSPoint pointer = [NSEvent mouseLocation];
    NSRect frame = window.frame;
    if (!NSPointInRect(pointer, frame)) return false;
    return pointer.y >= NSMaxY(frame) - top || pointer.y <= NSMinY(frame) + bottom;
}

// Keep the Live View pop-out shown while another app is active.
void dsh_window_floats(void *view) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if ([window isKindOfClass:[NSPanel class]]) ((NSPanel *)window).hidesOnDeactivate = NO;
    window.collectionBehavior |= NSWindowCollectionBehaviorCanJoinAllSpaces;
}

// The largest on-screen window of System Settings, in global top-left points.
static bool dsh_settings_window(CGRect *frame, CGWindowID *number) {
    CFArrayRef list = CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID);
    if (list == NULL) return false;
    NSArray *windows = CFBridgingRelease(list);
    bool found = false;
    CGFloat largest = 0;
    for (NSDictionary *info in windows) {
        if ([info[(__bridge NSString *)kCGWindowLayer] intValue] != 0) continue;
        pid_t pid = [info[(__bridge NSString *)kCGWindowOwnerPID] intValue];
        NSRunningApplication *owner = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        if (![owner.bundleIdentifier isEqualToString:@"com.apple.systempreferences"]) continue;
        CGRect bounds;
        NSDictionary *rect = info[(__bridge NSString *)kCGWindowBounds];
        if (rect == nil || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)rect, &bounds)) continue;
        CGFloat area = bounds.size.width * bounds.size.height;
        if (area <= largest) continue;
        largest = area;
        *frame = bounds;
        *number = [info[(__bridge NSString *)kCGWindowNumber] unsignedIntValue];
        found = true;
    }
    return found;
}

// Pin the permission guide across the bottom of System Settings' window, on
// top of it, while System Settings (or DSH, during the drag) is in front.
// Hidden otherwise, and while System Settings shows no window.
bool dsh_window_follow_settings(void *view, double height, double inset) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (window == nil) return false;
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    bool settings_front = [front.bundleIdentifier isEqualToString:@"com.apple.systempreferences"];
    bool self_front = front.processIdentifier == NSProcessInfo.processInfo.processIdentifier;
    CGRect settings;
    CGWindowID number = 0;
    if (!(settings_front || (self_front && window.isVisible)) || !dsh_settings_window(&settings, &number)) {
        if (window.isVisible) [window orderOut:nil];
        return false;
    }
    NSScreen *primary = NSScreen.screens.firstObject;
    CGFloat top = primary == nil ? 0 : NSMaxY(primary.frame);
    CGFloat width = MAX(settings.size.width - 2 * inset, 200);
    NSRect frame = NSMakeRect(settings.origin.x + inset,
                              top - (settings.origin.y + settings.size.height) + inset,
                              width, height);
    if (!NSEqualRects(window.frame, frame)) [window setFrame:frame display:YES];
    if ([window isKindOfClass:[NSPanel class]]) ((NSPanel *)window).hidesOnDeactivate = NO;
    window.level = NSFloatingWindowLevel;
    if (!window.isVisible) [window orderFrontRegardless];
    return true;
}
