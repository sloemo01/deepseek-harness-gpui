#include <ApplicationServices/ApplicationServices.h>
#include <unistd.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
  if (argc < 2) return 2;
  int key = atoi(argv[1]);
  CGEventFlags flags = 0;
  for (int i = 2; i < argc; i++) {
    if (!strcmp(argv[i], "cmd")) flags |= kCGEventFlagMaskCommand;
    if (!strcmp(argv[i], "shift")) flags |= kCGEventFlagMaskShift;
    if (!strcmp(argv[i], "alt")) flags |= kCGEventFlagMaskAlternate;
    if (!strcmp(argv[i], "ctrl")) flags |= kCGEventFlagMaskControl;
  }
  CGEventRef down = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)key, true);
  CGEventRef up = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)key, false);
  CGEventSetFlags(down, flags);
  CGEventSetFlags(up, flags);
  CGEventPost(kCGHIDEventTap, down);
  usleep(60000);
  CGEventPost(kCGHIDEventTap, up);
  CFRelease(down); CFRelease(up);
  return 0;
}
