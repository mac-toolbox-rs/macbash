/* finder.h: tells the Finder about Terminal, for Terminal itself and for Install MacBash.

   The Finder looks for a document's application in the desktop database of a disk. It puts an application there that it
   sees for the first time in a window, but nobody opens the Applications folder before the first double click on a
   text file. So Terminal is added here, with the icons of the application and of its documents. */
#include <Finder.h>
#include <Resources.h>
#include <string.h>

/* The application is in folder dir of volume vref. Without always nothing is written when the Finder knows it there. */
static void tell_finder(short vref, long dir, ConstStr255Param name, int always) {
  static const struct { OSType res; SignedByte kind; short size; } icons[] = {
    {'ICN#', 1, 256}, {'icl4', 2, 512}, {'icl8', 3, 1024}, {'ics#', 4, 64}, {'ics4', 5, 128}, {'ics8', 6, 256}};
  static const struct { OSType type; short id; } kinds[] = {{'APPL', 128}, {'TEXT', 129}}; /* tools/icon.py */
  DTPBRec d;
  Str255 file;
  short old = CurResFile(), res;
  unsigned i, k;
  memset(&d, 0, sizeof d);
  d.ioVRefNum = vref;
  if (PBDTGetPath(&d) != noErr) /* a disk without a database, such as a CD */
    return;
  d.ioNamePtr = file;
  d.ioFileCreator = 'bTrm';
  if (!always && PBDTGetAPPLSync(&d) == noErr && d.ioAPPLParID == dir && EqualString(file, name, false, true))
    return;
  memcpy(file, name, name[0] + 1u);
  d.ioDirID = dir;
  d.ioTagInfo = 0;
  if (PBDTAddAPPLSync(&d) != noErr)
    return;
  res = HOpenResFile(vref, dir, name, fsRdPerm);
  if (res != -1) {
    for (k = 0; k < sizeof kinds / sizeof *kinds; k++)
      for (i = 0; i < sizeof icons / sizeof *icons; i++) {
        Handle h = Get1Resource(icons[i].res, kinds[k].id);
        if (!h || GetHandleSize(h) < icons[i].size)
          continue;
        HLock(h);
        d.ioTagInfo = 0;
        d.ioDTBuffer = *h;
        d.ioDTReqCount = icons[i].size;
        d.ioIconType = icons[i].kind;
        d.ioFileType = kinds[k].type;
        PBDTAddIconSync(&d);
        HUnlock(h);
      }
    if (res != old)
      CloseResFile(res);
    UseResFile(old);
  }
  PBDTFlushSync(&d);
}
