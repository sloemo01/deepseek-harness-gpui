#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <stdio.h>
#include <unistd.h>
#include <fcntl.h>
#include <string.h>
int main(void) {
  const char *path = "/tmp/dsh57-runtime-lock";
  for (;;) {
    if (mkdir(path, 0777) == 0) break;
  }
  char buf[256];
  struct timespec ts; clock_gettime(CLOCK_REALTIME, &ts);
  struct tm tm; gmtime_r(&ts.tv_sec, &tm);
  char utc[64]; strftime(utc, sizeof utc, "%Y-%m-%dT%H:%M:%SZ", &tm);
  int n = snprintf(buf, sizeof buf, "lane=memory-base-light\npid=%d\nacquired=%s\n", getpid(), utc);
  char p2[256];
  snprintf(p2, sizeof p2, "%s/owner", path);
  int fd = open(p2, O_WRONLY|O_CREAT|O_TRUNC, 0666); if (fd >= 0) { write(fd, buf, n); close(fd); }
  snprintf(p2, sizeof p2, "%s/pid", path);
  fd = open(p2, O_WRONLY|O_CREAT|O_TRUNC, 0666); if (fd >= 0) { dprintf(fd, "%d\n", getpid()); close(fd); }
  printf("%s lock acquired pid=%d\n", utc, getpid());
  return 0;
}
