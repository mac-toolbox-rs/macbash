// What the Mac tells about itself: Mac OS 8.6 to 9.2.2 on PowerPC. The parts that have no counterpart here are the
// _nosupport.c files (see tools/build-fetch.py).
#include "fastfetch.h"
#include "common/time.h"
#include "detection/cpu/cpu.h"
#include "detection/disk/disk.h"
#include "detection/displayserver/displayserver.h"
#include "detection/font/font.h"
#include "detection/gpu/gpu.h"
#include "detection/host/host.h"
#include "detection/initsystem/initsystem.h"
#include "detection/localip/localip.h"
#include "detection/memory/memory.h"
#include "detection/os/os.h"
#include "detection/packages/packages.h"
#include "detection/processes/processes.h"
#include "detection/swap/swap.h"
#include "detection/terminalshell/terminalshell.h"
#include "detection/uptime/uptime.h"
#include "detection/users/users.h"
#include "detection/cpuusage/cpuusage.h"
#include "detection/de/de.h"
#include "detection/terminalsize/terminalsize.h"
#include "macosclassic/mac.h"

#include <Appearance.h>
#include <Files.h>
#include <Gestalt.h>
#include <Memory.h>
#include <NameRegistry.h>
#include <OpenTransport.h>
#include <OpenTransportProviders.h>
#include <Processes.h>
#include <Quickdraw.h>
#include <Script.h>
#include <TextUtils.h>
#include <Events.h>
#include <pty.h>
#include <sys/ioctl.h>
#include <unistd.h>

enum { DEVICE_IS_SCREEN = 13, DEVICE_IS_ACTIVE = 15 };

static const uint16_t romanHigh[128] = {
    0x00C4, 0x00C5, 0x00C7, 0x00C9, 0x00D1, 0x00D6, 0x00DC, 0x00E1, 0x00E0, 0x00E2, 0x00E4, 0x00E3, 0x00E5, 0x00E7, 0x00E9, 0x00E8,
    0x00EA, 0x00EB, 0x00ED, 0x00EC, 0x00EE, 0x00EF, 0x00F1, 0x00F3, 0x00F2, 0x00F4, 0x00F6, 0x00F5, 0x00FA, 0x00F9, 0x00FB, 0x00FC,
    0x2020, 0x00B0, 0x00A2, 0x00A3, 0x00A7, 0x2022, 0x00B6, 0x00DF, 0x00AE, 0x00A9, 0x2122, 0x00B4, 0x00A8, 0x2260, 0x00C6, 0x00D8,
    0x221E, 0x00B1, 0x2264, 0x2265, 0x00A5, 0x00B5, 0x2202, 0x2211, 0x220F, 0x03C0, 0x222B, 0x00AA, 0x00BA, 0x03A9, 0x00E6, 0x00F8,
    0x00BF, 0x00A1, 0x00AC, 0x221A, 0x0192, 0x2248, 0x2206, 0x00AB, 0x00BB, 0x2026, 0x00A0, 0x00C0, 0x00C3, 0x00D5, 0x0152, 0x0153,
    0x2013, 0x2014, 0x201C, 0x201D, 0x2018, 0x2019, 0x00F7, 0x25CA, 0x00FF, 0x0178, 0x2044, 0x20AC, 0x2039, 0x203A, 0xFB01, 0xFB02,
    0x2021, 0x00B7, 0x201A, 0x201E, 0x2030, 0x00C2, 0x00CA, 0x00C1, 0x00CB, 0x00C8, 0x00CD, 0x00CE, 0x00CF, 0x00CC, 0x00D3, 0x00D4,
    0xF8FF, 0x00D2, 0x00DA, 0x00DB, 0x00D9, 0x0131, 0x02C6, 0x02DC, 0x00AF, 0x02D8, 0x02D9, 0x02DA, 0x00B8, 0x02DD, 0x02DB, 0x02C7,
};

void ffMacAppendPascal(FFstrbuf* out, const unsigned char* text) {
    for (int i = 1; text && i <= text[0]; i++) {
        uint32_t c = text[i];
        if (c >= 0x80) {
            c = romanHigh[c - 0x80];
        }
        if (c < 0x80) {
            ffStrbufAppendC(out, (char) c);
        } else if (c < 0x800) {
            ffStrbufAppendC(out, (char) (0xC0 | c >> 6));
            ffStrbufAppendC(out, (char) (0x80 | (c & 0x3F)));
        } else {
            ffStrbufAppendC(out, (char) (0xE0 | c >> 12));
            ffStrbufAppendC(out, (char) (0x80 | (c >> 6 & 0x3F)));
            ffStrbufAppendC(out, (char) (0x80 | (c & 0x3F)));
        }
    }
}

bool ffMacAppendSystemString(FFstrbuf* out, short id) {
    StringHandle text = GetString(id);
    if (!text || !*text || !**text) {
        return false;
    }
    Str255 copy;
    memcpy(copy, *text, (size_t) **text + 1);
    ffMacAppendPascal(out, copy);
    return true;
}

static bool ask(OSType selector, SInt32* value) {
    return Gestalt(selector, value) == noErr;
}

void ffDetectOSImpl(FFOSResult* os) {
    SInt32 v = 0;
    ask(gestaltSystemVersion, &v);
    ffStrbufSetStatic(&os->name, "Mac OS");
    ffStrbufSetStatic(&os->id, "macosclassic");
    ffStrbufSetF(&os->version, "%x.%x", (unsigned) (v >> 8 & 0xFF), (unsigned) (v >> 4 & 15));
    if (v & 15) {
        ffStrbufAppendF(&os->version, ".%x", (unsigned) (v & 15));
    }
    ffStrbufSet(&os->versionID, &os->version);
    ffStrbufSetF(&os->prettyName, "Mac OS %s", os->version.chars);
}

const char* ffDetectHost(FFHostResult* host) {
    SInt32 v;
    ffStrbufSetStatic(&host->vendor, "Apple");
    if (ask('mnam', &v) && v) { // the name that the Finder shows, since Mac OS 8.5
        ffMacAppendPascal(&host->name, (const unsigned char*) (uintptr_t) (uint32_t) v);
    } else if (ask(gestaltMachineType, &v)) {
        Str255 name;
        GetIndString(name, -16395, (short) v);
        ffMacAppendPascal(&host->name, name);
    }
    return host->name.length ? nullptr : "Mac OS does not know the model";
}

const char* ffDetectCPUImpl(const FFCPUOptions* options, FFCPUResult* cpu) {
    static const struct {
        SInt32 type;
        const char* name;
    } names[] = {
        { 0x101, "PowerPC 601" }, { 0x103, "PowerPC 603" }, { 0x104, "PowerPC 604" }, { 0x106, "PowerPC 603e" },
        { 0x107, "PowerPC 603ev" }, { 0x108, "PowerPC G3 (750)" }, { 0x109, "PowerPC 604e" }, { 0x10A, "PowerPC 604ev" },
        { 0x10C, "PowerPC G4 (7400)" }, { 0x110, "PowerPC G4 (7450)" }, { 0x111, "PowerPC G4 (7455)" }, { 0x112, "PowerPC G4 (7447)" },
    };
    (void) options;
    SInt32 v;
    if (!ask(gestaltNativeCPUtype, &v)) {
        return "Gestalt does not know the processor";
    }
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        if (names[i].type == v) {
            ffStrbufSetStatic(&cpu->name, names[i].name);
        }
    }
    if (!cpu->name.length) {
        ffStrbufSetF(&cpu->name, "PowerPC (type 0x%lX)", (unsigned long) v);
    }
    // In Hz up to 2 GHz, or else in MHz (Mac OS 9.2)
    if (ask('mclk', &v) && v > 0) {
        cpu->frequencyBase = (uint32_t) v;
    } else if (ask('pclk', &v)) {
        cpu->frequencyBase = (uint32_t) (((uint32_t) v + 500000) / 1000000);
    }
    // _SC_NPROCESSORS_ONLN, which the C library knows and its headers don't name
    long n = sysconf(84);
    cpu->coresPhysical = cpu->coresLogical = cpu->coresOnline = (uint16_t) (n > 0 ? n : 1);
    return nullptr;
}

const char* ffGetCpuUsageInfo(FFlist* cpuTimes) {
    (void) cpuTimes;
    return "Mac OS does not keep it";
}

const char* ffDetectMemory(FFMemoryResult* ram) {
    SInt32 v, logical;
    if (!ask(gestaltPhysicalRAMSize, &v)) {
        return "Gestalt does not know the memory";
    }
    ram->bytesTotal = (uint32_t) v;
    if (!ask(gestaltLogicalRAMSize, &logical) || (uint32_t) logical < (uint32_t) v) {
        logical = v;
    }
    // What no program and not the system has. This program's own memory counts as used.
    uint64_t left = (uint32_t) TempFreeMem();
    uint64_t used = left < (uint32_t) logical ? (uint32_t) logical - left : 0;
    ram->bytesUsed = used < ram->bytesTotal ? used : ram->bytesTotal;
    return nullptr;
}

const char* ffDetectSwap(FFlist* result) {
    (void) result;
    return "Virtual memory: see the Memory control panel";
}

const char* ffDetectUptime(FFUptimeResult* result) {
    result->uptime = (uint64_t) (uint32_t) TickCount() * 1000 / 60;
    result->bootTime = ffTimeGetNow() - result->uptime;
    return nullptr;
}

const char* ffDetectDisksImpl(FFDiskOptions* options, FFlist* disks) {
    for (short i = 1;; i++) {
        XVolumeParam pb = {};
        Str255 name = {};
        pb.ioNamePtr = name;
        pb.ioVolIndex = i;
        if (PBXGetVolInfoSync(&pb) != noErr) {
            break;
        }
        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateS("/");
        ffMacAppendPascal(&path, name);
        const char* system = pb.ioVSigWord == 0x4244 && pb.ioVFSID == 0 ? "HFS"
            : pb.ioVSigWord == 0x482B && pb.ioVFSID == 0                ? "HFS+"
            : pb.ioVFSID == 0x4242                                      ? "High Sierra"
            : pb.ioVFSID == 0x4147                                      ? "ISO 9660"
            : pb.ioVFSID == 0x4953                                      ? "Foreign"
                                                                        : "Other";
        if (options->folders.length ? !ffStrbufSeparatedContain(&options->folders, &path, FF_DISK_FOLDER_SEPARATOR)
                                    : ffDiskMatchesFolderPatterns(&options->hideFolders, path.chars, FF_DISK_FOLDER_SEPARATOR)) {
            continue;
        }
        FFDisk* disk = FF_LIST_ADD(FFDisk, *disks);
        ffStrbufInitF(&disk->mountFrom, "%d", pb.ioVDrvInfo);
        ffStrbufInitCopy(&disk->mountpoint, &path);
        ffStrbufInitS(&disk->filesystem, system);
        ffStrbufInitS(&disk->name, path.chars + 1);
        disk->bytesTotal = pb.ioVTotalBytes;
        disk->bytesFree = pb.ioVFreeBytes;
        disk->filesUsed = (uint32_t) (pb.ioVFilCnt + pb.ioVDirCnt);
        disk->filesTotal = 0;
        disk->createTime = 0;
        disk->type = pb.ioVAtrb & 0x8080 ? FF_DISK_VOLUME_TYPE_REGULAR_BIT | FF_DISK_VOLUME_TYPE_READONLY_BIT : FF_DISK_VOLUME_TYPE_REGULAR_BIT;
    }
    return nullptr;
}

void ffConnectDisplayServerImpl(FFDisplayServerResult* ds) {
    ffStrbufSetStatic(&ds->dePrettyName, "Platinum");
    uint64_t id = 0;
    for (GDHandle d = GetDeviceList(); d; d = GetNextDevice(d)) {
        if (!TestDeviceAttribute(d, DEVICE_IS_SCREEN) || !TestDeviceAttribute(d, DEVICE_IS_ACTIVE)) {
            continue;
        }
        Rect r = (*d)->gdRect;
        FF_STRBUF_AUTO_DESTROY name = ffStrbufCreate();
        FFDisplayResult* display = ffdsAppendDisplay(ds, (uint32_t) (r.right - r.left), (uint32_t) (r.bottom - r.top), 0, 0, 0, 0, 0, 0,
            &name, FF_DISPLAY_TYPE_UNKNOWN, d == GetMainDevice(), ++id, 0, 0, "QuickDraw");
        if (display && (*d)->gdPMap) {
            display->bitDepth = 0; // bits for each color, of which Mac OS says nothing
        }
    }
}

const char* ffDetectGPUImpl(const FFGPUOptions* options, FFlist* gpus) {
    static const char display[] = "display";
    RegEntryIter all;
    RegEntryID entry;
    Boolean done = false;
    (void) options;
    if (RegistryEntryIterateCreate(&all) != noErr) {
        return "There is no Name Registry";
    }
    RegEntryIterationOp how = kRegIterDescendants;
    while (RegistryEntrySearch(&all, how, &entry, &done, "device_type", display, sizeof display) == noErr && !done) {
        char model[64] = {};
        RegPropertyValueSize size = sizeof model - 1;
        how = kRegIterContinue;
        if (RegistryPropertyGet(&entry, "model", model, &size) != noErr || !model[0]) {
            size = sizeof model - 1;
            if (RegistryPropertyGet(&entry, "name", model, &size) != noErr) {
                model[0] = 0;
            }
        }
        RegistryEntryIDDispose(&entry);
        if (!model[0] || strcmp(model, "offscreen-display") == 0) {
            continue;
        }
        FFGPUResult* gpu = FF_LIST_ADD(FFGPUResult, *gpus);
        memset(gpu, 0, sizeof *gpu);
        ffStrbufInitS(&gpu->name, model);
        ffStrbufInitS(&gpu->vendor, strncmp(model, "ATY,", 4) == 0 ? FF_GPU_VENDOR_NAME_AMD : strncmp(model, "NVDA,", 5) == 0 ? FF_GPU_VENDOR_NAME_NVIDIA : "");
        ffStrbufInit(&gpu->driver);
        ffStrbufInitStatic(&gpu->platformApi, "Name Registry");
        ffStrbufInit(&gpu->memoryType);
        gpu->index = FF_GPU_INDEX_UNSET;
        gpu->temperature = FF_GPU_TEMP_UNSET;
        gpu->coreUsage = FF_GPU_CORE_USAGE_UNSET;
        gpu->coreCount = FF_GPU_CORE_COUNT_UNSET;
        gpu->dedicated.total = gpu->dedicated.used = FF_GPU_VMEM_SIZE_UNSET;
        gpu->shared.total = gpu->shared.used = FF_GPU_VMEM_SIZE_UNSET;
        gpu->type = FF_GPU_TYPE_UNKNOWN;
    }
    RegistryEntryIterateDispose(&all);
    return nullptr;
}

const char* ffDetectFontImpl(FFFontResult* font) {
    static const ThemeFontID ids[] = { kThemeSystemFont, kThemeSmallSystemFont };
    for (int i = 0; i < 2; i++) {
        Str255 name;
        SInt16 size;
        Style style;
        if (GetThemeFont(ids[i], smSystemScript, name, &size, &style) == noErr) {
            ffMacAppendPascal(&font->fonts[i], name);
            ffStrbufAppendF(&font->fonts[i], " (%dpt)", size);
            ffStrbufAppendF(&font->display, "%s%s", i ? ", " : "", font->fonts[i].chars);
        }
    }
    return font->display.length ? nullptr : "The Appearance Manager does not tell";
}

const char* ffDetectDEVersion(const FFstrbuf* deName, FFstrbuf* result, FFDEOptions* options) {
    SInt32 v;
    (void) deName, (void) options;
    if (!ask('apvr', &v)) {
        return "The Appearance Manager is too old";
    }
    ffStrbufSetF(result, "%x.%x.%x", (unsigned) (v >> 8 & 0xFF), (unsigned) (v >> 4 & 15), (unsigned) (v & 15));
    return nullptr;
}

const char* ffDetectLocalIps(const FFLocalIpOptions* options, FFlist* results) {
    InetInterfaceInfo info;
    (void) options;
    if (InitOpenTransport() != noErr) {
        return "Open Transport does not start";
    }
    OSStatus err = OTInetGetInterfaceInfo(&info, kDefaultInetInterface);
    if (err == noErr && info.fAddress) {
        const unsigned char* a = (const unsigned char*) &info.fAddress;
        FFLocalIpResult* ip = FF_LIST_ADD(FFLocalIpResult, *results);
        ffStrbufInitStatic(&ip->name, "TCP/IP");
        ffStrbufInitF(&ip->ipv4, "%d.%d.%d.%d", a[0], a[1], a[2], a[3]);
        ffStrbufInit(&ip->ipv6);
        ffStrbufInit(&ip->mac);
        ffStrbufInit(&ip->flags);
        ip->mtu = ip->speed = -1;
        ip->defaultRoute = FF_LOCALIP_TYPE_NONE;
    }
    CloseOpenTransport();
    return err == noErr ? nullptr : "TCP/IP is not in use";
}

const char* ffDetectProcesses(const FFProcessesOptions* options, FFProcessesResult* result) {
    ProcessSerialNumber psn = { 0, kNoProcess };
    (void) options;
    while (GetNextProcess(&psn) == noErr) {
        result->processes++;
    }
    return nullptr;
}

bool ffDetectTerminalSize(FFTerminalSizeResult* result, bool fastOnly) {
    struct winsize size = {};
    (void) fastOnly;
    *result = (FFTerminalSizeResult) {};
    if (ioctl(STDOUT_FILENO, TIOCGWINSZ, &size) != 0) {
        return false;
    }
    result->rows = size.ws_row;
    result->columns = size.ws_col;
    return result->rows > 0 && result->columns > 0;
}

const char* ffDetectInitSystem(FFInitSystemResult* result) {
    (void) result;
    return "Mac OS has none";
}

const char* ffDetectUsers(FFUsersOptions* options, FFlist* users) {
    (void) options, (void) users;
    return "Mac OS has one user";
}

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    (void) result, (void) options;
}

static void setExe(FFstrbuf* exe, const char** name, const char* path) {
    ffStrbufSetS(exe, path);
    const char* slash = strrchr(exe->chars, '/');
    *name = slash ? slash + 1 : exe->chars;
}

const FFShellResult* ffDetectShell() {
    static FFShellResult r;
    static bool done;
    if (!done) {
        done = true;
        const char* shell = getenv("SHELL");
        ffStrbufInit(&r.processName), ffStrbufInit(&r.exe), ffStrbufInit(&r.exePath), ffStrbufInit(&r.prettyName), ffStrbufInit(&r.version);
        r.tty = -1;
        setExe(&r.exe, &r.exeName, shell ? shell : "bash");
        ffStrbufSet(&r.exePath, &r.exe);
        ffStrbufSetS(&r.processName, r.exeName);
        ffStrbufSetS(&r.prettyName, r.exeName);
        if (getenv("BRUSH_VERSION")) {
            ffStrbufSetF(&r.version, "(brush %s)", getenv("BRUSH_VERSION"));
        }
    }
    return &r;
}

const FFTerminalResult* ffDetectTerminal() {
    static FFTerminalResult r;
    static bool done;
    if (!done) {
        done = true;
        const char* program = getenv("TERM_PROGRAM");
        ffStrbufInit(&r.processName), ffStrbufInit(&r.exe), ffStrbufInit(&r.exePath), ffStrbufInit(&r.prettyName), ffStrbufInit(&r.version), ffStrbufInit(&r.tty);
        if (!program) {
            program = getenv("SSH_CONNECTION") ? "SSH" : "Console";
        }
        setExe(&r.exe, &r.exeName, program);
        ffStrbufSetS(&r.processName, program);
        ffStrbufSetS(&r.prettyName, program);
    }
    return &r;
}
