/* LaunchServices requires the bundle executable to be a Mach-O binary. This
   trampoline re-enters the packaging shell script as data, so the script can
   own the small amount of environment and stderr setup without being exposed
   directly to AppleSystemPolicy. */
#include <mach-o/dyld.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
  char executable[PATH_MAX];
  char resolved[PATH_MAX];
  uint32_t size = sizeof(executable);
  if (_NSGetExecutablePath(executable, &size) != 0 || realpath(executable, resolved) == NULL) {
    return 1;
  }
  char *slash = strrchr(resolved, '/');
  if (slash == NULL) {
    return 1;
  }
  *slash = '\0';
  char script[PATH_MAX];
  if (snprintf(script, sizeof(script), "%s/../Resources/launch.sh", resolved) >= (int)sizeof(script)) {
    return 1;
  }
  char **arguments = calloc((size_t)argc + 2, sizeof(char *));
  if (arguments == NULL) {
    return 1;
  }
  arguments[0] = "/bin/sh";
  arguments[1] = script;
  for (int index = 1; index < argc; index += 1) {
    arguments[index + 1] = argv[index];
  }
  execv("/bin/sh", arguments);
  return 1;
}
