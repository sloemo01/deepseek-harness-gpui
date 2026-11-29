#include <ApplicationServices/ApplicationServices.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void postkey(CGKeyCode code, bool cmd, bool shift, bool ctrl, bool alt) {
  CGEventRef down = CGEventCreateKeyboardEvent(NULL, code, true);
  CGEventRef up = CGEventCreateKeyboardEvent(NULL, code, false);
  CGEventFlags flags = 0;
  if (cmd) flags |= kCGEventFlagMaskCommand;
  if (shift) flags |= kCGEventFlagMaskShift;
  if (ctrl) flags |= kCGEventFlagMaskControl;
  if (alt) flags |= kCGEventFlagMaskAlternate;
  CGEventSetFlags(down, flags);
  CGEventSetFlags(up, flags);
  if (cmd) { CGEventRef cd=CGEventCreateKeyboardEvent(NULL,55,true); CGEventPost(kCGHIDEventTap,cd); CFRelease(cd); usleep(20000); }
  if (ctrl) { CGEventRef xd=CGEventCreateKeyboardEvent(NULL,59,true); CGEventPost(kCGHIDEventTap,xd); CFRelease(xd); usleep(20000); }
  if (shift) { CGEventRef sd=CGEventCreateKeyboardEvent(NULL,56,true); CGEventPost(kCGHIDEventTap,sd); CFRelease(sd); usleep(20000); }
  CGEventPost(kCGHIDEventTap, down); usleep(40000);
  CGEventPost(kCGHIDEventTap, up); usleep(20000);
  if (shift) { CGEventRef su=CGEventCreateKeyboardEvent(NULL,56,false); CGEventPost(kCGHIDEventTap,su); CFRelease(su); }
  if (ctrl) { CGEventRef xu=CGEventCreateKeyboardEvent(NULL,59,false); CGEventPost(kCGHIDEventTap,xu); CFRelease(xu); }
  if (cmd) { CGEventRef cu=CGEventCreateKeyboardEvent(NULL,55,false); CGEventPost(kCGHIDEventTap,cu); CFRelease(cu); }
  CFRelease(down); CFRelease(up);
}
int main(int argc, char **argv) {
  if (argc < 2) return 2;
  if (!strcmp(argv[1], "click") && argc == 4) {
    CGPoint p = CGPointMake(strtod(argv[2], 0), strtod(argv[3], 0));
    CGEventRef move = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, move); CFRelease(move); usleep(50000);
    CGEventRef down = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, p, kCGMouseButtonLeft);
    CGEventRef up = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, p, kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, down); usleep(60000); CGEventPost(kCGHIDEventTap, up);
    CFRelease(down); CFRelease(up); return 0;
  }
  if (!strcmp(argv[1], "move") && argc == 4) {
    CGPoint p = CGPointMake(strtod(argv[2], 0), strtod(argv[3], 0));
    CGEventRef move = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, move); CFRelease(move); return 0;
  }
  if (!strcmp(argv[1], "scroll") && argc == 5) {
    CGPoint p = CGPointMake(strtod(argv[2], 0), strtod(argv[3], 0));
    CGEventRef move = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, move); CFRelease(move); usleep(50000);
    int amount = atoi(argv[4]);
    CGEventRef scroll = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitLine, 1, amount);
    CGEventPost(kCGHIDEventTap, scroll); CFRelease(scroll); return 0;
  }
  if (!strcmp(argv[1], "key") && argc >= 3) {
    int code = atoi(argv[2]);
    bool cmd=false, shift=false, ctrl=false, alt=false;
    for (int i=3;i<argc;i++) {
      if (!strcmp(argv[i],"cmd")) cmd=true;
      if (!strcmp(argv[i],"shift")) shift=true;
      if (!strcmp(argv[i],"ctrl")) ctrl=true;
      if (!strcmp(argv[i],"alt")) alt=true;
    }
    postkey((CGKeyCode)code, cmd, shift, ctrl, alt); return 0;
  }
  return 2;
}
