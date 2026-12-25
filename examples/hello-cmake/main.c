#include "greet.h"

int main(int argc, char **argv) {
  greet(argc > 1 ? argv[1] : "Macintosh");
  return 0;
}
