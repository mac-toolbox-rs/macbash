/* In Startup Items: starts the shell that is on the disk Work. */
#include <macspawn.h>
int main(void) { return mac_open("/Work/brush", 0); }
