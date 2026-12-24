#pragma once
#include "common/FFstrbuf.h"

/// Appends a Mac string (MacRoman, with its length first) as UTF-8.
void ffMacAppendPascal(FFstrbuf* out, const unsigned char* text);
/// Appends a string of the System file, such as the owner's name (-16096) or the Mac's (-16413). Tells if there is one.
bool ffMacAppendSystemString(FFstrbuf* out, short id);
