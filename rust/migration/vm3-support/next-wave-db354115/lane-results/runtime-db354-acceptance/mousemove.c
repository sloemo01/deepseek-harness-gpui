#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
int main(int argc, char **argv) {
  if (argc != 3) return 2;
  CGPoint p = CGPointMake(strtod(argv[1], 0), strtod(argv[2], 0));
  CGEventRef move = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
  CGEventPost(kCGHIDEventTap, move);
  CFRelease(move);
  return 0;
}
