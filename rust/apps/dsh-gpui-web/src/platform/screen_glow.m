// A blue glow along the edges of every display while the agent uses the real
// pointer and keyboard. Each display gets one borderless panel over its whole
// frame, menu bar and Dock included. The panels never take clicks, focus or
// a place in screen sharing, and sit above full-screen applications.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

static NSMutableArray<NSPanel *> *glows;
static id screensObserver;

// How far the glow reaches in from each edge, in points.
static const CGFloat GlowDepth = 34;

static CGColorRef glowColor(CGFloat alpha) {
    return [NSColor colorWithSRGBRed:0.10 green:0.52 blue:1.0 alpha:alpha].CGColor;
}

// One edge: strongest at the screen's edge, fading to nothing inward.
static CAGradientLayer *edge(CGRect frame, CGPoint start, CGPoint end) {
    CAGradientLayer *layer = [CAGradientLayer layer];
    layer.frame = frame;
    layer.colors = @[ (__bridge id)glowColor(0.85), (__bridge id)glowColor(0.35), (__bridge id)glowColor(0) ];
    layer.locations = @[ @0, @0.25, @1 ];
    layer.startPoint = start;
    layer.endPoint = end;
    return layer;
}

static NSPanel *glowPanel(NSScreen *screen, BOOL still) {
    NSRect frame = screen.frame;
    NSPanel *panel = [[NSPanel alloc] initWithContentRect:frame
                                                styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                                  backing:NSBackingStoreBuffered
                                                    defer:NO];
    [panel setFrame:frame display:NO];
    panel.releasedWhenClosed = NO;
    panel.hidesOnDeactivate = NO;
    panel.opaque = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.hasShadow = NO;
    panel.ignoresMouseEvents = YES;
    panel.level = NSStatusWindowLevel;
    panel.sharingType = NSWindowSharingNone;
    panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorStationary
        | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorIgnoresCycle;

    NSView *view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, frame.size.width, frame.size.height)];
    view.wantsLayer = YES;
    CALayer *root = view.layer;
    CGFloat w = frame.size.width, h = frame.size.height, d = MIN(GlowDepth, MIN(w, h) / 4);
    // Layer coordinates start at the bottom left.
    [root addSublayer:edge(CGRectMake(0, h - d, w, d), CGPointMake(0.5, 1), CGPointMake(0.5, 0))];
    [root addSublayer:edge(CGRectMake(0, 0, w, d), CGPointMake(0.5, 0), CGPointMake(0.5, 1))];
    [root addSublayer:edge(CGRectMake(0, 0, d, h), CGPointMake(0, 0.5), CGPointMake(1, 0.5))];
    [root addSublayer:edge(CGRectMake(w - d, 0, d, h), CGPointMake(1, 0.5), CGPointMake(0, 0.5))];
    if (!still) {
        CABasicAnimation *pulse = [CABasicAnimation animationWithKeyPath:@"opacity"];
        pulse.fromValue = @1.0;
        pulse.toValue = @0.55;
        pulse.duration = 1.4;
        pulse.autoreverses = YES;
        pulse.repeatCount = HUGE_VALF;
        pulse.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut];
        [root addAnimation:pulse forKey:@"pulse"];
    }
    panel.contentView = view;
    return panel;
}

static void removeGlows(void) {
    for (NSPanel *panel in glows) [panel orderOut:nil];
    glows = nil;
}

static void layOut(void) {
    removeGlows();
    BOOL still = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    glows = [NSMutableArray array];
    for (NSScreen *screen in NSScreen.screens) {
        NSPanel *panel = glowPanel(screen, still);
        [panel orderFrontRegardless];
        [glows addObject:panel];
    }
}

// Show or remove the glow. Call on the main thread; repeated calls with the
// same value do nothing.
void dsh_screen_glow(bool on) {
    if (!NSThread.isMainThread) return;
    if (!on) {
        if (screensObserver) [NSNotificationCenter.defaultCenter removeObserver:screensObserver];
        screensObserver = nil;
        removeGlows();
        return;
    }
    if (glows) return;
    layOut();
    // Displays added, removed or rearranged while the glow shows.
    screensObserver = [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationDidChangeScreenParametersNotification
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *note) {
                    if (glows) layOut();
                }];
}
