/* "Install" on the disk that tools/cargo-install-disk.py makes: runs the script install.sh beside it with the disk's
   own brush, in the folder brush of the startup disk. */
#include <Files.h>
#include <Folders.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;
char *__mac_folder_path(short vol, long dir, char *buf, size_t size);

static int install(void) {
  char here[512], shell[600], script[600], path[600], home[600];
  char *args[] = {shell, "--noprofile", "--norc", "--no-config", script, here, NULL};
  short vol;
  long dir;
  pid_t child;
  int err, status;
  char *end;
  if (!getcwd(here, sizeof here) || FindFolder(kOnSystemDisk, kPreferencesFolderType, 0, &vol, &dir) != noErr ||
      !__mac_folder_path(vol, dir, path, sizeof path))
    return puts("Can't find the startup disk."), 1;
  end = strchr(path + 1, '/');  /* /Macintosh HD/System Folder/Preferences */
  if (end)
    *end = 0;
  snprintf(home, sizeof home, "%s/brush", path);
  snprintf(shell, sizeof shell, "%s/shell", here);
  snprintf(script, sizeof script, "%s/install.sh", here);
  if (chdir(home) != 0)
    return printf("There is no %s yet. Install bash first, from its own disk.\n", home), 1;
  setenv("HOME", home, 1);
  snprintf(path, sizeof path, "%s/tmp", home);
  mkdir(path, 0777);
  setenv("TMPDIR", path, 1);    /* the shell's $(...) keeps its text there */
  err = posix_spawn(&child, shell, NULL, NULL, args, environ);
  if (err)
    return printf("Can't start %s: %s\n", shell, strerror(err)), 1;
  if (waitpid(child, &status, 0) != child)
    return 1;
  return status != 0;
}

int main(void) {
  int failed;
  puts("Installing cargo, rustc and pef-ld. This takes some minutes.\n");
  failed = install();
  puts(failed ? "\nThey are not installed." : "\nDone. In a new Terminal window, or over SSH: cargo new app");
  return failed;
}
