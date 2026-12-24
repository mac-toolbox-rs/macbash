/* What the C library of the Mac lacks. */
#include <unistd.h>

/* Only the option --timeout of upload-pack and git daemon wants it: they
   then wait for a dead connection until it ends. */
unsigned alarm(unsigned seconds)
{
	(void)seconds;
	return 0;
}

/* Git makes its objects and packs read-only. On the Mac that locks a file:
   nobody could rename or delete it, nor the repository. */
#include <sys/stat.h>

int git_mac_chmod(const char *path, mode_t mode)
{
	return chmod(path, mode | S_IWUSR);
}

int git_mac_fchmod(int fd, mode_t mode)
{
	return fchmod(fd, mode | S_IWUSR);
}
