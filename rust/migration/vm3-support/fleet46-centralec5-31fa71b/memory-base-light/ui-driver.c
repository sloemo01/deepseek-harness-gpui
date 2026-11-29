#include <ApplicationServices/ApplicationServices.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void move_to(double x, double y) {
  CGPoint p = CGPointMake(x, y);
  CGEventRef e = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
  CGEventPost(kCGHIDEventTap, e);
  CFRelease(e);
  usleep(25000);
}

static void click_at(double x, double y) {
  CGPoint p = CGPointMake(x, y);
  move_to(x, y);
  CGEventRef down = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, p, kCGMouseButtonLeft);
  CGEventRef up = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, p, kCGMouseButtonLeft);
  CGEventPost(kCGHIDEventTap, down);
  usleep(60000);
  CGEventPost(kCGHIDEventTap, up);
  CFRelease(down);
  CFRelease(up);
  usleep(120000);
}

static void type_text(const char *s) {
  for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
    UniChar ch = *p;
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, 0, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, 0, false);
    CGEventKeyboardSetUnicodeString(down, 1, &ch);
    CGEventKeyboardSetUnicodeString(up, 1, &ch);
    CGEventPost(kCGHIDEventTap, down);
    CGEventPost(kCGHIDEventTap, up);
    CFRelease(down);
    CFRelease(up);
    usleep(16000);
  }
}

int main(int argc, char **argv) {
  if (argc < 2) return 2;
  if (!strcmp(argv[1], "click") && argc == 4) {
    click_at(atof(argv[2]), atof(argv[3]));
    return 0;
  }
  if (!strcmp(argv[1], "type") && argc == 3) {
    type_text(argv[2]);
    return 0;
  }
  if (!strcmp(argv[1], "hover-grid") && argc == 8) {
    double x1 = atof(argv[2]), y1 = atof(argv[3]), x2 = atof(argv[4]), y2 = atof(argv[5]);
    int rows = atoi(argv[6]), cols = atoi(argv[7]);
    for (int r = 0; r < rows; r++) {
      for (int c = 0; c < cols; c++) {
        double x = x1 + (cols > 1 ? (x2 - x1) * c / (cols - 1) : 0);
        double y = y1 + (rows > 1 ? (y2 - y1) * r / (rows - 1) : 0);
        move_to(x, y);
      }
    }
    return 0;
  }
  fprintf(stderr, "usage: ui-driver click X Y | type TEXT | hover-grid X1 Y1 X2 Y2 ROWS COLS\n");
  return 2;
}
