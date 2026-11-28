#include <ApplicationServices/ApplicationServices.h>
#include <unistd.h>
#include <stdlib.h>
int main(int argc, char **argv) {
  if (argc != 3) return 2;
  double x = strtod(argv[1], 0), y = strtod(argv[2], 0);
  CGPoint p = CGPointMake(x, y);
  CGEventRef down = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, p, kCGMouseButtonLeft);
  CGEventRef up = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, p, kCGMouseButtonLeft);
  CGEventPost(kCGHIDEventTap, down);
  usleep(70000);
  CGEventPost(kCGHIDEventTap, up);
  CFRelease(down); CFRelease(up);
  return 0;
}
