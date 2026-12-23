// The emergency stop shortcut, Control-Option-Command-Period.
//
// A Carbon hot key needs no Accessibility or Input Monitoring access and
// delivers only this one chord, never other keystrokes. It is registered only
// while DSH may use the real pointer and keyboard. While registered, a
// one-second timer asks Rust whether that is still so and unregisters it when
// it is not, so nothing stays registered or scheduled when control has ended.
#import <Carbon/Carbon.h>
#import <Foundation/Foundation.h>
#import <stdatomic.h>

typedef void (*DSHStop)(void);
typedef bool (*DSHArmed)(void);

static const OSType Signature = 'DSHs';
static EventHotKeyRef hotKey;
static EventHandlerRef handler;
static NSTimer *watch;
static DSHStop onStop;
static DSHArmed stillArmed;
static atomic_bool registered;

static OSStatus pressed(EventHandlerCallRef next, EventRef event, void *data) {
    EventHotKeyID key;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL, sizeof key, NULL, &key) != noErr
        || key.signature != Signature)
        return eventNotHandledErr;
    if (onStop) onStop();
    return noErr;
}

static void disarm(void) {
    [watch invalidate];
    watch = nil;
    if (hotKey) UnregisterEventHotKey(hotKey);
    hotKey = NULL;
    atomic_store(&registered, false);
}

static void arm(void) {
    if (hotKey) return;
    if (!handler) {
        EventTypeSpec spec = {kEventClassKeyboard, kEventHotKeyPressed};
        if (InstallApplicationEventHandler(&pressed, 1, &spec, NULL, &handler) != noErr) {
            handler = NULL;
            NSLog(@"DSH stop shortcut: handler not installed");
            return;
        }
    }
    EventHotKeyID key = {Signature, 1};
    if (RegisterEventHotKey(kVK_ANSI_Period, cmdKey | optionKey | controlKey, key, GetApplicationEventTarget(), 0,
                            &hotKey) != noErr) {
        hotKey = NULL;
        NSLog(@"DSH stop shortcut: another app holds Control-Option-Command-Period");
        return;
    }
    atomic_store(&registered, true);
    watch = [NSTimer scheduledTimerWithTimeInterval:1.0 repeats:YES block:^(NSTimer *timer) {
        if (!stillArmed || !stillArmed()) disarm();
    }];
}

void dsh_stop_key_arm(DSHStop stop, DSHArmed armed) {
    dispatch_async(dispatch_get_main_queue(), ^{
        onStop = stop;
        stillArmed = armed;
        arm();
    });
}

bool dsh_stop_key_registered(void) { return atomic_load(&registered); }
