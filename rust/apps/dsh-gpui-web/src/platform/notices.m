// Notices a plugin's page asks for, through macOS's notification center.
//
// The first one makes macOS ask the person whether DSH may show any. The
// answers arrive on other queues and are passed on in the main one.
#import <AppKit/AppKit.h>
#import <UserNotifications/UserNotifications.h>

typedef void (*DSHNoticeHeard)(const char *key, const char *what);

static NSString *const Category = @"dsh-plugin";
static DSHNoticeHeard onHeard;

static void tell(NSString *key, const char *what) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (onHeard) onHeard(key.UTF8String, what);
    });
}

@interface DSHNotices : NSObject <UNUserNotificationCenterDelegate>
@end

@implementation DSHNotices
// Also while DSH is in front, as in the original.
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))done {
    done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList | UNNotificationPresentationOptionSound);
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
    didReceiveNotificationResponse:(UNNotificationResponse *)response
             withCompletionHandler:(void (^)(void))done {
    BOOL dismissed = [response.actionIdentifier isEqualToString:UNNotificationDismissActionIdentifier];
    tell(response.notification.request.identifier, dismissed ? "close" : "click");
    done();
}
@end

static UNUserNotificationCenter *notificationCenter(void) {
    // Without a bundle there is no center, and asking for it raises.
    if (NSBundle.mainBundle.bundleIdentifier == nil) return nil;
    static DSHNotices *notices;
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    if (!notices) {
        notices = [DSHNotices new];
        center.delegate = notices;
        UNNotificationCategory *category =
            [UNNotificationCategory categoryWithIdentifier:Category
                                                   actions:@[]
                                         intentIdentifiers:@[]
                                                   options:UNNotificationCategoryOptionCustomDismissAction];
        [center setNotificationCategories:[NSSet setWithObject:category]];
    }
    return center;
}

void dsh_notice_show(const char *key, const char *title, const char *body, bool silent, DSHNoticeHeard heard) {
    onHeard = heard;
    NSString *name = @(key);
    UNUserNotificationCenter *center = notificationCenter();
    if (!center) {
        tell(name, "error");
        return;
    }
    UNMutableNotificationContent *content = [UNMutableNotificationContent new];
    content.title = @(title);
    content.body = @(body);
    content.categoryIdentifier = Category;
    if (!silent) content.sound = UNNotificationSound.defaultSound;
    UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:name content:content trigger:nil];
    UNAuthorizationOptions options = UNAuthorizationOptionAlert | UNAuthorizationOptionSound;
    [center requestAuthorizationWithOptions:options
                          completionHandler:^(BOOL granted, NSError *refused) {
                              if (!granted) {
                                  NSLog(@"DSH notices: macOS does not show them: %@", refused.localizedDescription ?: @"switched off");
                                  tell(name, "error");
                                  return;
                              }
                              [center addNotificationRequest:request
                                       withCompletionHandler:^(NSError *failed) { tell(name, failed ? "error" : "show"); }];
                          }];
}

void dsh_notice_close(const char *key) {
    UNUserNotificationCenter *center = notificationCenter();
    NSArray<NSString *> *names = @[@(key)];
    [center removePendingNotificationRequestsWithIdentifiers:names];
    [center removeDeliveredNotificationsWithIdentifiers:names];
}
