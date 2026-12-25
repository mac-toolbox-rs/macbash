// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! The disks of classic Mac OS, from its File Manager.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use super::{FsUsage, MountInfo};

/// The File Manager's `XVolumeParam` (its fields are aligned to 2 bytes).
#[repr(C, packed(2))]
struct XVolumeParam {
    link: u32,
    kind: i16,
    trap: i16,
    command: u32,
    completion: u32,
    result: i16,
    name: *mut u8,
    volume: i16,
    version: u32,
    index: i16,
    created: u32,
    modified: u32,
    attributes: u16,
    root_files: u16,
    bitmap: u16,
    alloc_ptr: u16,
    blocks: u16,
    block_size: u32,
    clump: u32,
    first_block: u16,
    next_id: u32,
    free_blocks: u16,
    signature: u16,
    drive: i16,
    driver: i16,
    file_system: i16,
    backed_up: u32,
    sequence: i16,
    writes: u32,
    files: u32,
    folders: u32,
    finder: [i32; 8],
    total_bytes: u64,
    free_bytes: u64,
}
const _: () = assert!(size_of::<XVolumeParam>() == 138);

unsafe extern "C" {
    fn PBXGetVolInfoSync(block: *mut XVolumeParam) -> i16;
}

/// The volume with this index (from 1), or with this reference number when the index is 0.
fn volume(index: i16, reference: i16) -> Option<(XVolumeParam, Vec<u8>)> {
    let mut name = [0u8; 256];
    // SAFETY: the structure is plain numbers and a pointer, and all may be 0.
    let mut block: XVolumeParam = unsafe { std::mem::zeroed() };
    block.name = name.as_mut_ptr();
    block.index = index;
    block.volume = reference;
    // SAFETY: the block and the name live until the call is over.
    if unsafe { PBXGetVolInfoSync(&raw mut block) } != 0 {
        return None;
    }
    block.name = std::ptr::null_mut();
    // A colon in a path is a slash in the name on the disk, as in the C library.
    let name = name[1..=name[0] as usize].iter().map(|&c| if c == b'/' { b':' } else { c }).collect();
    Some((block, name))
}

/// Every volume on the desktop, the startup disk first.
pub(super) fn read_fs_list() -> Vec<MountInfo> {
    (1..).map_while(|index| volume(index, 0)).map(|(block, name)| {
        let fs_type = match (block.file_system as u16, block.signature) {
            (0, 0x4244) => "hfs",
            (0, 0x482B) => "hfs+",
            (0, 0xD2D7) => "mfs",
            (0x4242 | 0x4147 | 0x4953, _) => "iso9660",
            _ => "other",
        };
        let drive = block.drive;
        let mut mount_dir = b"/".to_vec();
        mount_dir.extend_from_slice(&name);
        MountInfo {
            dev_id: (block.volume as u16).to_string(),      // st_dev of its files
            dev_name: if drive > 0 { format!("disk{drive}") } else { String::from_utf8_lossy(&name).into_owned() },
            fs_type: fs_type.to_string(),
            mount_root: OsString::new(),
            mount_dir: OsString::from_vec(mount_dir),
            mount_option: String::new(),
            remote: drive <= 0,         // a file server's volume is on no drive
            dummy: false,
        }
    }).collect()
}

/// The size of a volume and its free space.
///
/// # Errors
/// If the volume is gone.
pub fn volume_usage(mount: &MountInfo) -> Result<FsUsage, String> {
    let reference = mount.dev_id.parse::<u16>().unwrap_or(0) as i16;
    let (block, _) = volume(0, reference).filter(|_| reference != 0).ok_or("No such volume")?;
    // Block sizes grow with the disk, so this divides without a rest.
    let size = u64::from(block.block_size).max(512);
    let free = block.free_bytes / size;
    let used = u64::from(block.files) + u64::from(block.folders);
    // The numbers that a disk can give to files: 32 bits, but no more files than blocks on the older format.
    let most = match block.signature {
        _ if block.attributes & 0x8080 != 0 => used, // locked
        0x482B => u64::from(u32::MAX),
        _ => 65535,
    };
    Ok(FsUsage {
        blocksize: size,
        blocks: block.total_bytes / size,
        bfree: free,
        bavail: free,
        bavail_top_bit_set: false,
        files: most.max(used),
        ffree: most.saturating_sub(used),
    })
}
