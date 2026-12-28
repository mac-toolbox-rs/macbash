/* names.h: file names between the Toolbox (MacRoman) and programs (UTF-8), for Terminal and Install MacBash. */
#include <stddef.h>
#include <string.h>

/* The SDK's: the length in MacRoman, or -1 when it lacks a character; a Mac name as programs write it. */
int __mac_to_roman(const char *s, size_t len, unsigned char *out, unsigned size);
size_t __mac_posix_name(const unsigned char *name, char *out, size_t size);
/* The name of an item that the Finder has a stand-in for, as "??? Notes#353F.txt": its length, or 0 for a plain one. */
unsigned __mac_long_name(short vref, long dir, unsigned char *name, char out[256]);

/* Text from a program, such as a path, for the screen, with "?" for what the Mac's fonts lack. Text in MacRoman stays as it
   is. Gives the length, at most size. */
static size_t mac_text(const char *s, size_t len, unsigned char *out, size_t size) {
  int all = __mac_to_roman(s, len, out, (unsigned)size);
  size_t n = 0;
  if (all >= 0)
    return (size_t)all < size ? (size_t)all : size;
  while (len && n < size) {
    unsigned char c = (unsigned char)*s;
    size_t k = c < 0xC0 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
    if (k > len)
      k = len;
    if (__mac_to_roman(s, k, out + n, 1) == 1)
      n++;
    else if (c != 0xCC && c != 0xCD)    /* a mark for the letter before it */
      out[n++] = '?';
    s += k;
    len -= k;
  }
  return n;
}
