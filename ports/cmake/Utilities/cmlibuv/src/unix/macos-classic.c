/* scandir, which the C library of classic Mac OS does not have. */
#include <dirent.h>
#include <errno.h>
#include <stdlib.h>
#include <string.h>

int scandir(const char* path,
            struct dirent*** list,
            int (*filter)(const struct dirent*),
            int (*compare)(const struct dirent**, const struct dirent**)) {
  struct dirent** entries = NULL;
  struct dirent** more;
  struct dirent* entry;
  size_t count = 0;
  size_t room = 0;
  int err = 0;
  DIR* dir = opendir(path);

  if (dir == NULL)
    return -1;

  while (errno = 0, (entry = readdir(dir)) != NULL) {
    if (filter != NULL && !filter(entry))
      continue;
    if (count == room) {
      room = room ? 2 * room : 32;
      more = realloc(entries, room * sizeof(*entries));
      if (more == NULL)
        break;
      entries = more;
    }
    entries[count] = malloc(sizeof(*entry));
    if (entries[count] == NULL)
      break;
    memcpy(entries[count++], entry, sizeof(*entry));
  }
  err = errno;
  closedir(dir);

  if (err != 0) {
    while (count > 0)
      free(entries[--count]);
    free(entries);
    errno = err;
    return -1;
  }

  if (compare != NULL && count > 1)
    qsort(entries, count, sizeof(*entries),
          (int (*)(const void*, const void*)) compare);
  *list = entries;
  return (int) count;
}
