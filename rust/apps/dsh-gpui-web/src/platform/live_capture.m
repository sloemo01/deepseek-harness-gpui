// Live View. Session lifetime and AppKit observers live on main;
// ScreenCaptureKit's output queue only exchanges a single retained surface,
// and packs it for a browser page that asked for the next picture.
#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <CoreVideo/CoreVideo.h>
#import <ImageIO/ImageIO.h>
#import <unistd.h>
#import <stdatomic.h>

typedef enum { LiveOK, LiveHidden, LiveTarget, LivePermission, LiveFailure } LiveStatus;
typedef void (*Receive)(void *, const uint8_t *, size_t, size_t, size_t);
// One packed picture for a page, or with no bytes the reason the capture ended.
typedef void (*Deliver)(void *, int, const uint8_t *, size_t, size_t, size_t);
typedef void (*Release)(void *);

// Ownership counters for the teardown proof: capture objects alive, streams
// started and not yet stopped, retained pixel surfaces, and liveness timers.
// All four are zero once every viewer is closed and its stream has stopped.
static atomic_llong liveObjects, liveStreams, liveSurfaces, liveWatchers;

static void retainSurface(CVPixelBufferRef buffer) {
    CVPixelBufferRetain(buffer);
    atomic_fetch_add(&liveSurfaces, 1);
}

static void releaseSurface(CVPixelBufferRef buffer) {
    if (!buffer) return;
    CVPixelBufferRelease(buffer);
    atomic_fetch_sub(&liveSurfaces, 1);
}

static void reportTeardown(void) {
    if (atomic_load(&liveStreams) || atomic_load(&liveSurfaces) || atomic_load(&liveWatchers)
        || atomic_load(&liveObjects)) return;
    NSLog(@"DSH live view: teardown complete; no streams, surfaces, timers or captures remain");
}

// DSH need not be the active app: the agent's action may bring the target
// forward while DSH's window stays in sight beside it.
static BOOL visible(NSWindow *window) {
    return window && !NSApp.hidden && window.visible && !window.miniaturized
        && window.onActiveSpace && (window.occlusionState & NSWindowOcclusionStateVisible);
}

// How long a host window that was just shown may lack a visible occlusion
// state: macOS computes it after the window first appears.
static const NSTimeInterval HostSettle = 1.0;
static NSMapTable<NSWindow *, NSNumber *> *shownAt;

// Whether `window` is shown: visible, or ordered in within HostSettle and not
// yet measured. A window that stays covered counts as hidden after that.
static BOOL shown(NSWindow *window) {
    if (visible(window)) return YES;
    if (!window || NSApp.hidden || !window.visible || window.miniaturized || !window.onActiveSpace) return NO;
    if (!shownAt) shownAt = [NSMapTable weakToStrongObjectsMapTable];
    NSNumber *at = [shownAt objectForKey:window];
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    if (!at) {
        [shownAt setObject:@(now) forKey:window];
        return YES;
    }
    return now - at.doubleValue < HostSettle;
}

// Backstop the immediate lock/sleep/deactivation notifications even if a
// notification arrived before registration. Unlocked sessions omit the key.
static BOOL unlocked(void) {
    NSDictionary *session = CFBridgingRelease(CGSessionCopyCurrentDictionary());
    return session && ![session[@"CGSSessionScreenIsLocked"] boolValue];
}

// A window may be occluded by DSH; it must still exist on the active desktop
// and belong to the same PID. This is metadata, never a display capture.
static CGRect targetBounds(pid_t pid, CGWindowID window) {
    NSArray *rows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, window));
    NSDictionary *row = rows.firstObject;
    NSDictionary *geometry = row[(__bridge NSString *)kCGWindowBounds];
    CGRect bounds;
    if ([row[(__bridge NSString *)kCGWindowNumber] unsignedIntValue] != window
        || [row[(__bridge NSString *)kCGWindowOwnerPID] intValue] != pid
        || ![row[(__bridge NSString *)kCGWindowIsOnscreen] boolValue]
        || !geometry || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)geometry, &bounds))
        return CGRectNull;
    return bounds;
}

// Long-edge limits of a captured frame, in pixels. Rust checks the same cap.
enum { LiveMinEdge = 320, LiveMaxEdge = 4096 };
// Frames per second: 30 while watching, 60 while the person drives the window.
enum { LiveMinRate = 15, LiveMaxRate = 60, LiveRate = 30 };

static uint32_t clampEdge(uint32_t edge) { return MAX(LiveMinEdge, MIN(LiveMaxEdge, edge)); }

// `size` is the window in points and `scale` its pixels per point, so a
// Retina window can be captured at its own pixel size, never above it.
static SCStreamConfiguration *configuration(CGSize size, uint32_t edge, CGFloat scale, uint32_t rate) {
    if (!isfinite(size.width) || !isfinite(size.height) || size.width < 1 || size.height < 1) return nil;
    CGFloat pixels = isfinite(scale) ? MAX(1.0, MIN(scale, 3.0)) : 1.0;
    CGFloat ratio = MIN(pixels, (CGFloat)clampEdge(edge) / MAX(size.width, size.height));
    SCStreamConfiguration *config = [SCStreamConfiguration new];
    config.width = MAX(1, lround(size.width * ratio));
    config.height = MAX(1, lround(size.height * ratio));
    config.pixelFormat = kCVPixelFormatType_32BGRA;
    config.queueDepth = 3;
    config.minimumFrameInterval = CMTimeMake(1, (int32_t)MAX(LiveMinRate, MIN(LiveMaxRate, rate)));
    config.showsCursor = NO;
    config.capturesAudio = NO;
    config.scalesToFit = YES;
    if (@available(macOS 14.0, *)) {
        config.ignoreShadowsSingleWindow = YES;
        config.ignoreGlobalClipSingleWindow = YES;
        config.preservesAspectRatio = YES;
        config.shouldBeOpaque = YES;
    }
    if (@available(macOS 14.2, *)) config.includeChildWindows = NO;
    return config;
}

// ContentRect is in surface points, not necessarily output pixels. Check the
// origin and aspect, allowing a single pixel of rounding in the smaller axis.
// Checking both current bounds and frame geometry covers in-flight resizes.
static BOOL fillsSurface(NSDictionary *info, CGSize source, size_t width, size_t height) {
    id value = info[SCStreamFrameInfoContentRect];
    CGRect content;
    if (![value isKindOfClass:NSDictionary.class]
        || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)value, &content)
        || CGRectIsEmpty(content) || !width || !height) return NO;
    CGFloat w = content.size.width, h = content.size.height;
    return fabs(content.origin.x) <= 0.5 && fabs(content.origin.y) <= 0.5
        && fabs(w * height - h * width) <= MAX(w, h)
        && fabs(source.width * height - source.height * width) <= MAX(source.width, source.height);
}

// A JPEG of `frame`, in base64. Nil when the surface cannot be read.
static NSData *packed(CVPixelBufferRef frame) {
    if (CVPixelBufferGetPixelFormatType(frame) != kCVPixelFormatType_32BGRA
        || CVPixelBufferLockBaseAddress(frame, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) return nil;
    NSMutableData *jpeg = [NSMutableData data];
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate(CVPixelBufferGetBaseAddress(frame), CVPixelBufferGetWidth(frame),
        CVPixelBufferGetHeight(frame), 8, CVPixelBufferGetBytesPerRow(frame), space,
        kCGBitmapByteOrder32Little | (CGBitmapInfo)kCGImageAlphaNoneSkipFirst);
    CGImageRef image = context ? CGBitmapContextCreateImage(context) : NULL;
    CGImageDestinationRef file = image
        ? CGImageDestinationCreateWithData((__bridge CFMutableDataRef)jpeg, CFSTR("public.jpeg"), 1, NULL) : NULL;
    BOOL done = NO;
    if (file) {
        CGImageDestinationAddImage(file, image, (__bridge CFDictionaryRef)@{
            (__bridge NSString *)kCGImageDestinationLossyCompressionQuality: @0.8 });
        done = CGImageDestinationFinalize(file);
        CFRelease(file);
    }
    CGImageRelease(image);
    CGContextRelease(context);
    CGColorSpaceRelease(space);
    CVPixelBufferUnlockBaseAddress(frame, kCVPixelBufferLock_ReadOnly);
    return done ? [jpeg base64EncodedDataWithOptions:0] : nil;
}

static LiveStatus readyFor(pid_t pid, CGWindowID window);

@interface DSHLiveCapture : NSObject <SCStreamOutput, SCStreamDelegate> {
    __weak NSWindow *_host;
    pid_t _pid;
    CGWindowID _window;
    CGRect _bounds; // immutable, from the explicit open; never scale stale clicks
    uint32_t _edge; // requested long edge of a frame, in pixels
    uint32_t _streamEdge; // the long edge the running stream was configured with
    uint32_t _rate; // requested frames per second
    uint32_t _streamRate; // the rate the running stream was configured with
    CGFloat _scale; // pixels per point of the captured window
    SCStream *_stream;
    BOOL _starting;
    BOOL _received;
    NSTimeInterval _opened;
    NSTimeInterval _lastPoll;
    dispatch_source_t _watch;
    // Mutable fields shared with the sample queue are exchanged under a lock.
    LiveStatus _status;
    CVPixelBufferRef _latest;
    BOOL _wanted; // the page took the last picture and waits for the next
    // Set for a capture that a browser page shows instead of a DSH window.
    // Several pages may each have one; none takes the window's own capture.
    Deliver _deliver;
    Release _release;
    void *_page;
    dispatch_queue_t _samples;
}
- (instancetype)initForPage:(void *)page deliver:(Deliver)deliver release:(Release)release;
- (void)openForPage:(pid_t)pid window:(CGWindowID)window;
- (void)want;
- (BOOL)same;
- (void)open:(NSWindow *)host pid:(pid_t)pid window:(CGWindowID)window bounds:(CGRect)bounds;
- (void)resize:(uint32_t)edge;
- (void)setFirstEdge:(uint32_t)edge;
- (void)end:(LiveStatus)reason;
- (LiveStatus)checkTarget;
- (LiveStatus)poll:(Receive)receive context:(void *)context;
@end

// Rapid close/reopen cannot start a second stream while the first stops.
// There is no persistent capture object or pixel cache behind this barrier.
static dispatch_group_t running;
static __weak DSHLiveCapture *current;

@implementation DSHLiveCapture

- (instancetype)init {
    if ((self = [super init])) {
        atomic_fetch_add(&liveObjects, 1);
        _rate = LiveRate;
    }
    return self;
}

- (instancetype)initForPage:(void *)page deliver:(Deliver)deliver release:(Release)release {
    if ((self = [self init])) {
        _page = page;
        _deliver = deliver;
        _release = release;
    }
    return self;
}

- (void)dealloc {
    if (_release) _release(_page);
    atomic_fetch_sub(&liveObjects, 1);
    dispatch_async(dispatch_get_main_queue(), ^{ reportTeardown(); });
}

- (void)stopStream {
    if (!_stream || _starting) return;
    SCStream *stream = _stream;
    BOOL page = _deliver != NULL;
    _stream = nil;
    [stream stopCaptureWithCompletionHandler:^(NSError *error) {
        atomic_fetch_sub(&liveStreams, 1);
        if (!page) dispatch_group_leave(running);
        dispatch_async(dispatch_get_main_queue(), ^{ reportTeardown(); });
    }];
}

- (void)end:(LiveStatus)reason {
    // Notifications can arrive outside the main queue. No stream work or
    // framework calls are performed while holding the frame exchange lock.
    if (!NSThread.isMainThread) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self end:reason]; });
        return;
    }
    CVPixelBufferRef frame;
    @synchronized (self) {
        if (_status != LiveOK) return;
        _status = reason;
        frame = _latest;
        _latest = NULL;
    }
    releaseSurface(frame);
    if (current == self) current = nil;
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [NSDistributedNotificationCenter.defaultCenter removeObserver:self];
    [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:self];
    if (_watch) {
        dispatch_source_cancel(_watch);
        _watch = nil;
        atomic_fetch_sub(&liveWatchers, 1);
    }
    [_stream removeStreamOutput:self type:SCStreamOutputTypeScreen error:NULL];
    // A pending start must finish before requesting stop. Its completion owns
    // this session until then; late frames are already disallowed above.
    [self stopStream];
    if (_deliver) _deliver(_page, reason, NULL, 0, 0, 0);
}

// A page is in sight of its own browser, which the page checks itself.
- (BOOL)hostShown { return _deliver || shown(_host); }

- (void)hidden:(NSNotification *)notification { [self end:LiveHidden]; }

- (void)setFirstEdge:(uint32_t)edge { _edge = clampEdge(edge); }

// Match the frame size to the pane. A running stream is reconfigured in
// place; a starting one is reconfigured once it has started.
- (void)resize:(uint32_t)edge {
    if (_status != LiveOK) return;
    _edge = clampEdge(edge);
    [self applyEdge];
}

- (void)setRate:(uint32_t)rate {
    if (_status != LiveOK) return;
    _rate = MAX(LiveMinRate, MIN(LiveMaxRate, rate));
    [self applyEdge];
}

- (void)applyEdge {
    if (_status != LiveOK || !_stream || _starting || (_edge == _streamEdge && _rate == _streamRate)) return;
    SCStreamConfiguration *config = configuration(_bounds.size, _edge, _scale, _rate);
    if (!config) return;
    _streamEdge = _edge;
    _streamRate = _rate;
    __weak DSHLiveCapture *owner = self;
    [_stream updateConfiguration:config completionHandler:^(NSError *error) {
        if (!error) return;
        dispatch_async(dispatch_get_main_queue(), ^{ [owner end:LiveFailure]; });
    }];
}
- (void)occlusionChanged:(NSNotification *)notification {
    if (![self hostShown]) [self end:LiveHidden];
}

- (LiveStatus)checkTarget {
    if (_status != LiveOK) return _status;
    if (![self hostShown] || !unlocked()) [self end:LiveHidden];
    else if (!CGRectEqualToRect(_bounds, targetBounds(_pid, _window))) [self end:LiveTarget];
    return _status;
}

- (void)beginStream:(SCWindow *)window {
    if ([self checkTarget] != LiveOK) return;
    if (window.windowID != _window || window.owningApplication.processID != _pid || !window.onScreen
        || !CGRectEqualToRect(_bounds, window.frame)) return [self end:LiveTarget];
    SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:window];
    if (@available(macOS 14.0, *)) {
        if (filter.pointPixelScale >= 1) _scale = filter.pointPixelScale;
    }
    SCStreamConfiguration *config = configuration(window.frame.size, _edge, _scale, _rate);
    if (!config) return [self end:LiveTarget];
    SCStream *stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:self];
    if (![stream addStreamOutput:self type:SCStreamOutputTypeScreen sampleHandlerQueue:_samples error:NULL])
        return [self end:LiveFailure];
    _stream = stream;
    _streamEdge = _edge;
    _streamRate = _rate;
    _starting = YES;
    atomic_fetch_add(&liveStreams, 1);
    if (!_deliver) dispatch_group_enter(running);
    [stream startCaptureWithCompletionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            self->_starting = NO;
            if (error) [self end:LiveFailure];
            if (self->_status != LiveOK) [self stopStream];
            else [self applyEdge];
        });
    }];
}

- (void)resolveWindow {
    if (_status != LiveOK) return;
    pid_t pid = _pid;
    CGWindowID window = _window;
    __weak DSHLiveCapture *owner = self;
    [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES
        completionHandler:^(SCShareableContent *content, NSError *error) {
            SCWindow *match = nil;
            for (SCWindow *candidate in content.windows) {
                if (candidate.windowID == window && candidate.owningApplication.processID == pid) {
                    match = candidate;
                    break;
                }
            }
            dispatch_async(dispatch_get_main_queue(), ^{
                if (error) [owner end:LiveFailure];
                else [owner beginStream:match];
            });
        }];
}

- (void)open:(NSWindow *)host pid:(pid_t)pid window:(CGWindowID)window bounds:(CGRect)bounds {
    if (!_deliver) {
        [current end:LiveHidden];
        current = self;
    }
    _samples = dispatch_queue_create("dsh.live-view.frames", DISPATCH_QUEUE_SERIAL);
    _host = host;
    _pid = pid;
    _window = window;
    _bounds = bounds;
    // macOS 13 cannot report the window's own scale; DSH's display is the
    // usual one. macOS 14 replaces this from the capture filter.
    _scale = host.backingScaleFactor;
    _lastPoll = _opened = NSProcessInfo.processInfo.systemUptime;
    NSNotificationCenter *workspace = NSWorkspace.sharedWorkspace.notificationCenter;
    if (!_deliver) {
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        [center addObserver:self selector:@selector(hidden:) name:NSApplicationDidHideNotification object:NSApp];
        for (NSString *name in @[NSWindowWillMiniaturizeNotification, NSWindowWillCloseNotification])
            [center addObserver:self selector:@selector(hidden:) name:name object:host];
        [center addObserver:self selector:@selector(occlusionChanged:)
            name:NSWindowDidChangeOcclusionStateNotification object:host];
        [workspace addObserver:self selector:@selector(hidden:)
            name:NSWorkspaceActiveSpaceDidChangeNotification object:nil];
    }
    for (NSString *name in @[NSWorkspaceWillSleepNotification, NSWorkspaceScreensDidSleepNotification,
                              NSWorkspaceSessionDidResignActiveNotification])
        [workspace addObserver:self selector:@selector(hidden:) name:name object:nil];
    [NSDistributedNotificationCenter.defaultCenter addObserver:self selector:@selector(hidden:)
        name:@"com.apple.screenIsLocked" object:nil suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];

    // Static windows need not send any frames. Check liveness separately at
    // 1 Hz, off the UI thread, including on systems without streamDidBecomeInactive.
    __weak DSHLiveCapture *owner = self;
    _watch = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0,
        dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
    dispatch_source_set_timer(_watch, dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC),
        NSEC_PER_SEC, NSEC_PER_MSEC * 100);
    dispatch_source_set_event_handler(_watch, ^{
        @autoreleasepool {
            if (!unlocked()) [owner end:LiveHidden];
            else if (!CGRectEqualToRect(bounds, targetBounds(pid, window))) [owner end:LiveTarget];
            else dispatch_async(dispatch_get_main_queue(), ^{
                // Backstop a detached viewer that stopped polling without Drop.
                // A page's capture ends with the page and only has to begin.
                DSHLiveCapture *capture = owner;
                if (!capture) return;
                NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
                if (!capture->_deliver && now - capture->_lastPoll > 2.0) [capture end:LiveHidden];
                if (capture->_deliver && !capture->_received && now - capture->_opened > 8.0)
                    [capture end:LiveFailure];
            });
        }
    });
    dispatch_resume(_watch);
    atomic_fetch_add(&liveWatchers, 1);
    if (_deliver) return [self resolveWindow];
    if (!running) running = dispatch_group_create();
    dispatch_group_notify(running, dispatch_get_main_queue(), ^{ [owner resolveWindow]; });
}

- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error { [self end:LiveFailure]; }
- (void)streamDidBecomeInactive:(SCStream *)stream { [self end:LiveTarget]; }

- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sample
        ofType:(SCStreamOutputType)type {
    @autoreleasepool {
        if (type != SCStreamOutputTypeScreen || !CMSampleBufferIsValid(sample)) return;
        NSArray *attachments = (__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(sample, false);
        NSNumber *value = [attachments.firstObject objectForKey:SCStreamFrameInfoStatus];
        if (!value || value.integerValue == SCFrameStatusIdle) return;
        if (value.integerValue != SCFrameStatusComplete && value.integerValue != SCFrameStatusStarted)
            return [self end:LiveTarget];
        CVPixelBufferRef buffer = CMSampleBufferGetImageBuffer(sample);
        if (!buffer || !CMSampleBufferDataIsReady(sample)) return;
        if (!fillsSurface(attachments.firstObject, _bounds.size,
                          CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer))) {
            // A stream-start marker may not describe a completed image.
            if (value.integerValue == SCFrameStatusComplete) [self end:LiveTarget];
            return;
        }
        CVPixelBufferRef previous;
        @synchronized (self) {
            if (_status != LiveOK) return;
            previous = _latest;
            retainSurface(buffer);
            _latest = buffer;
        }
        releaseSurface(previous);
        if (_deliver) [self deliverLatest];
    }
}

// On the sample queue: pack the newest surface once the page wants one.
- (void)deliverLatest {
    CVPixelBufferRef frame;
    @synchronized (self) {
        if (_status != LiveOK || !_wanted || !_latest) return;
        frame = _latest;
        _latest = NULL;
        _wanted = NO;
    }
    size_t width = CVPixelBufferGetWidth(frame), height = CVPixelBufferGetHeight(frame);
    NSData *picture = packed(frame);
    releaseSurface(frame);
    if (!picture) return [self end:LiveFailure];
    _received = YES;
    _deliver(_page, LiveOK, picture.bytes, picture.length, width, height);
}

- (void)want {
    @synchronized (self) { _wanted = YES; }
    dispatch_queue_t samples = _samples;
    if (samples) dispatch_async(samples, ^{ @autoreleasepool { [self deliverLatest]; } });
}

// Whether the window is still what the pictures showed. From any thread.
- (BOOL)same {
    return _status == LiveOK && _samples && unlocked() && CGRectEqualToRect(_bounds, targetBounds(_pid, _window));
}

- (void)openForPage:(pid_t)pid window:(CGWindowID)window {
    if (_status != LiveOK) return;
    LiveStatus ready = readyFor(pid, window);
    if (ready != LiveOK) return [self end:ready];
    [self open:nil pid:pid window:window bounds:targetBounds(pid, window)];
}

- (LiveStatus)poll:(Receive)receive context:(void *)context {
    if (_status != LiveOK) return _status;
    _lastPoll = NSProcessInfo.processInfo.systemUptime;
    if (!shown(_host)) [self end:LiveHidden];
    CVPixelBufferRef frame;
    @synchronized (self) {
        frame = _latest;
        _latest = NULL;
    }
    if (!frame) {
        if (!_received && NSProcessInfo.processInfo.systemUptime - _opened > 8.0) [self end:LiveFailure];
        return _status;
    }
    size_t width = CVPixelBufferGetWidth(frame), height = CVPixelBufferGetHeight(frame);
    size_t stride = CVPixelBufferGetBytesPerRow(frame);
    if (CVPixelBufferGetPixelFormatType(frame) == kCVPixelFormatType_32BGRA && width && height
        && width <= LiveMaxEdge && height <= LiveMaxEdge && stride >= width * 4 && stride <= SIZE_MAX / height
        && CVPixelBufferGetDataSize(frame) >= stride * height
        && CVPixelBufferLockBaseAddress(frame, kCVPixelBufferLock_ReadOnly) == kCVReturnSuccess) {
        const uint8_t *pixels = CVPixelBufferGetBaseAddress(frame);
        if (pixels) {
            receive(context, pixels, width, height, stride);
            _received = YES;
        }
        CVPixelBufferUnlockBaseAddress(frame, kCVPixelBufferLock_ReadOnly);
    } else {
        [self end:LiveFailure];
    }
    releaseSurface(frame);
    return _status;
}
@end

// Every check of dsh_live_start that does not depend on the window showing
// the capture.
static LiveStatus readyFor(pid_t pid, CGWindowID window) {
    if (pid <= 0 || pid == getpid() || !window) return LiveTarget;
    if (!unlocked()) return LiveHidden;
    // macOS 13.5 can run DSH but lacks single-window shadow/clip controls.
    // Never forward input against a surface with an unknown content inset.
    if (@available(macOS 14.0, *)) {} else return LiveFailure;
    // Never raise the system permission prompt from a viewer that is
    // reopening by itself. The user can grant access and reopen.
    if (!CGPreflightScreenCaptureAccess()) return LivePermission;
    CGRect bounds = targetBounds(pid, window);
    return CGRectIsNull(bounds) || CGRectIsEmpty(bounds) ? LiveTarget : LiveOK;
}

// A caller that would open a window to host the capture asks
// first, so a capture that cannot start never shows an empty window.
int dsh_live_ready(int32_t pid, uint32_t window) {
    @autoreleasepool {
        if (pid <= 0 || pid == getpid() || !window) return LiveTarget;
        if (!NSThread.isMainThread || NSApp.hidden) return LiveHidden;
        return readyFor(pid, window);
    }
}

int dsh_live_start(void *hostView, int32_t pid, uint32_t window, uint32_t edge, void **token) {
    @autoreleasepool {
        if (pid <= 0 || pid == getpid() || !window) return LiveTarget;
        if (!NSThread.isMainThread) return LiveHidden;
        // DSH's own window, also while another application is active.
        NSWindow *host = hostView ? ((__bridge NSView *)hostView).window : nil;
        if (!shown(host)) return LiveHidden;
        LiveStatus ready = readyFor(pid, window);
        if (ready != LiveOK) return ready;
        CGRect bounds = targetBounds(pid, window);
        DSHLiveCapture *capture = [DSHLiveCapture new];
        [capture setFirstEdge:edge];
        [capture open:host pid:pid window:window bounds:bounds];
        *token = (__bridge_retained void *)capture;
        return LiveOK;
    }
}

void dsh_live_rate(void *token, uint32_t rate) {
    @autoreleasepool {
        [(__bridge DSHLiveCapture *)token setRate:rate];
    }
}

void dsh_live_resize(void *token, uint32_t edge) {
    @autoreleasepool {
        [(__bridge DSHLiveCapture *)token resize:edge];
    }
}

int dsh_live_check_target(void *token) {
    @autoreleasepool {
        return [(__bridge DSHLiveCapture *)token checkTarget];
    }
}

int dsh_live_poll(void *token, Receive receive, void *context) {
    @autoreleasepool {
        return [(__bridge DSHLiveCapture *)token poll:receive context:context];
    }
}

void dsh_live_drop(void *token) {
    @autoreleasepool {
        DSHLiveCapture *capture = (__bridge_transfer DSHLiveCapture *)token;
        [capture end:LiveHidden];
    }
}

// Capture a window for a browser page, from any thread. `deliver` gets the
// pictures the page asked for and at last the reason the capture ended;
// `release` then frees `page`. The token is dropped like any other.
void *dsh_live_page_start(int32_t pid, uint32_t window, uint32_t edge, uint32_t rate,
                          Deliver deliver, Release release, void *page) {
    @autoreleasepool {
        DSHLiveCapture *capture = [[DSHLiveCapture alloc] initForPage:page deliver:deliver release:release];
        dispatch_async(dispatch_get_main_queue(), ^{
            [capture setFirstEdge:edge];
            [capture setRate:rate];
            [capture openForPage:pid window:window];
        });
        return (__bridge_retained void *)capture;
    }
}

void dsh_live_page_want(void *token) {
    @autoreleasepool { [(__bridge DSHLiveCapture *)token want]; }
}

void dsh_live_page_tune(void *token, uint32_t edge, uint32_t rate) {
    @autoreleasepool {
        DSHLiveCapture *capture = (__bridge DSHLiveCapture *)token;
        dispatch_async(dispatch_get_main_queue(), ^{
            [capture setRate:rate];
            [capture resize:edge];
        });
    }
}

bool dsh_live_page_same(void *token) {
    @autoreleasepool { return [(__bridge DSHLiveCapture *)token same]; }
}

bool dsh_live_locked(void) {
    @autoreleasepool { return !unlocked(); }
}

// Copies the four ownership counters into `out` in declaration order.
void dsh_live_counts(int64_t out[4]) {
    out[0] = atomic_load(&liveObjects);
    out[1] = atomic_load(&liveStreams);
    out[2] = atomic_load(&liveSurfaces);
    out[3] = atomic_load(&liveWatchers);
}
