"""Disk images with an Apple partition map and one volume."""
import shutil, struct, subprocess

BLOCK = 512


class DiskError(Exception):
    """A disk could not be built or read; the message says why."""


# ---------------------------------------------------------------------------
# Apple partition maps
# ---------------------------------------------------------------------------


def _entry(total, start, count, name, kind, status):
    block = bytearray(BLOCK)
    block[0:2] = b"PM"
    block[4:16] = struct.pack(">III", total, start, count)
    block[16:48] = name.encode("mac_roman").ljust(32, b"\0")
    block[48:80] = kind.encode("ascii").ljust(32, b"\0")
    block[80:92] = struct.pack(">III", 0, count, status)
    return block


DRIVER_TYPES = ("Apple_Driver", "Apple_Driver43", "Apple_Driver43_CD", "Apple_Driver_ATA", "Apple_Driver_ATAPI")


def load_drivers(donor):
    """Reads the driver descriptor block, the driver partitions' entries and their blocks from a donor disk.

    The donor is a disk that Apple's partitioning software set up. The runner uses the A/UX 3.1.1
    hard-disk image (a SCSI driver for a Mac II or Quadra ROM) and the Mac OS 9 development VM disk
    (ATA drivers, for the PowerPC machine). Returns (descriptor block, [(entry, start, blocks)]).
    The drivers are written at the same block numbers, which the descriptor block holds.
    """
    try:
        with open(donor, "rb") as handle:
            ddm = bytearray(handle.read(BLOCK))
            if ddm[:2] != b"ER":
                raise DiskError(f"{donor} has no driver descriptor map")
            drivers, index = [], 1
            while True:
                handle.seek(BLOCK * index)
                entry = bytearray(handle.read(BLOCK))
                if entry[:2] != b"PM":
                    break
                total, start, count = struct.unpack(">III", entry[4:16])
                kind = entry[48:80].split(b"\0")[0].decode("ascii", "replace")
                status = struct.unpack(">I", entry[88:92])[0]
                if kind in DRIVER_TYPES and status & 1:
                    handle.seek(BLOCK * start)
                    drivers.append((entry, start, handle.read(BLOCK * count)))
                if index >= total:
                    break
                index += 1
    except OSError as error:
        raise DiskError(f"cannot read the driver donor {donor}: {error}")
    if not drivers:
        raise DiskError(f"{donor} has no driver partitions")
    return ddm, drivers


def write_partitioned(out, volume_blocks, drivers, write_volume, label="Macintosh HD", status=0xB7):
    """Writes an image: descriptor, partition map, drivers (or none), then the HFS partition.

    `drivers` is load_drivers()'s result or None (a data disk with no driver of its own).
    `write_volume(handle)` writes the HFS partition's blocks.
    """
    if drivers:
        ddm, parts = drivers
        start = max(at + len(data) // BLOCK for _, at, data in parts)
    else:
        parts, start = [], 64
        ddm = bytearray(BLOCK)
        ddm[0:2] = b"ER"
    total = start + volume_blocks
    ddm[2:8] = struct.pack(">HI", BLOCK, total)
    count = 2 + len(parts)
    entries = [_entry(count, 1, 63, "Apple", "Apple_partition_map", 0x37)]
    for entry, _, _ in parts:
        entry[4:8] = struct.pack(">I", count)
        entries.append(entry)
    entries.append(_entry(count, start, volume_blocks, label, "Apple_HFS", status))
    with open(out, "wb") as handle:
        handle.write(ddm)
        for entry in entries:
            handle.write(entry)
        for _, at, data in parts:
            handle.seek(BLOCK * at)
            handle.write(data)
        handle.seek(BLOCK * start)
        write_volume(handle)
    return start


def blank_volume(out, megabytes, name, driver_donor=None):
    """Makes a partitioned disk with one empty HFS volume (hformat from hfsutils formats it).

    With a driver donor the disk carries its drivers, which a Mac OS 9 ATA disk and a SCSI disk
    of a 68k Mac need to be mounted; without one it has the map only.
    """
    drivers = load_drivers(driver_donor) if driver_donor else None
    start = max(at + len(data) // BLOCK for _, at, data in drivers[1]) if drivers else 64
    blocks = megabytes * 2048 - start
    # 0x4000037F is the status Mac OS 9 gives its own HFS partitions; with 0xB7 (what the A/UX
    # disk has, enough for a 68k ROM) Mac OS 9's ATA driver did not mount the volume.
    write_partitioned(out, blocks, drivers, lambda handle: handle.truncate((start + blocks) * BLOCK), name, 0x4000037F)
    if shutil.which("hformat") is None:
        raise DiskError("hformat (hfsutils) is not installed")
    result = subprocess.run(["hformat", "-f", "-l", name, str(out), "1"], capture_output=True, text=True)
    if result.returncode != 0:
        raise DiskError(f"hformat failed: {(result.stderr or result.stdout).strip()}")
    return start
