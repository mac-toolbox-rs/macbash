/* What libuv expects of a Unix and classic Mac OS does not have. */
#ifndef UV_MACOS_CLASSIC_H
#define UV_MACOS_CLASSIC_H

#include <errno.h>
#include <grp.h>
#include <signal.h>
#include <sys/socket.h>
#include <unistd.h>

/* Only so that the code for descriptors sent through a socket compiles: no
 * message has any. */
struct cmsghdr {
  socklen_t cmsg_len;
  int cmsg_level;
  int cmsg_type;
};
#define SCM_RIGHTS 1
#define CMSG_ALIGN(n) (((n) + 3) & ~(size_t) 3)
#define CMSG_LEN(n) (CMSG_ALIGN(sizeof(struct cmsghdr)) + (n))
#define CMSG_SPACE(n) (CMSG_ALIGN(sizeof(struct cmsghdr)) + CMSG_ALIGN(n))
#define CMSG_DATA(c) ((unsigned char*) ((c) + 1))
#define CMSG_FIRSTHDR(m) \
  ((m)->msg_controllen >= sizeof(struct cmsghdr) \
     ? (struct cmsghdr*) (m)->msg_control : (struct cmsghdr*) 0)
#define CMSG_NXTHDR(m, c) ((struct cmsghdr*) 0)

#define if_nametoindex(name) 0

/* sysconf fails, and libuv then takes one processor. */
#define _SC_NPROCESSORS_ONLN (-1)

/* One user. */
#define setuid(id) (errno = EPERM, -1)
#define setgid(id) (errno = EPERM, -1)
#define setgroups(n, list) (errno = EPERM, -1)

#endif
