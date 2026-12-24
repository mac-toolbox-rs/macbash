#include "greet.h"
#include <Gestalt.h>
#include <stdio.h>

void greet(const char *name) {
  SInt32 system = 0;
  Gestalt(gestaltSystemVersion, &system);
  printf("Hello, %s! This is Mac OS %d.%d.%d.\n", name, (int)(system >> 8), (int)(system >> 4 & 15), (int)(system & 15));
}
