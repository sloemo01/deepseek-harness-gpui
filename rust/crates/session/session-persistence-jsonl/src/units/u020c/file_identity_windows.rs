use crate::JsonlPhysicalIdentity;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io;
use std::mem::{MaybeUninit, size_of};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::Path;

#[repr(C)]
struct FileInformation {
    attributes: u32,
    creation_time: [u32; 2],
    last_access_time: [u32; 2],
    last_write_time: [u32; 2],
    volume_serial_number: u32,
    size_high: u32,
    size_low: u32,
    link_count: u32,
    index_high: u32,
    index_low: u32,
}

#[repr(C)]
struct FileBasicInformation {
    creation_time: i64,
    last_access_time: i64,
    last_write_time: i64,
    change_time: i64,
    attributes: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInformation) -> i32;
    fn GetFileInformationByHandleEx(
        handle: *mut c_void,
        class: i32,
        info: *mut c_void,
        size: u32,
    ) -> i32;
}

pub fn file_identity(path: &Path) -> io::Result<JsonlPhysicalIdentity> {
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_BASIC_INFO_CLASS: i32 = 0;
    const UNIX_EPOCH_NS: i128 = 11_644_473_600_000_000_000;

    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let handle = file.as_raw_handle();
    let mut info = MaybeUninit::<FileInformation>::uninit();
    let mut basic = MaybeUninit::<FileBasicInformation>::uninit();
    // SAFETY: the live file owns the handle. Each buffer matches the Win32
    // structure the function initializes on success.
    let (info, basic) = unsafe {
        if GetFileInformationByHandle(handle, info.as_mut_ptr()) == 0
            || GetFileInformationByHandleEx(
                handle,
                FILE_BASIC_INFO_CLASS,
                basic.as_mut_ptr().cast(),
                size_of::<FileBasicInformation>() as u32,
            ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        (info.assume_init(), basic.assume_init())
    };
    Ok(JsonlPhysicalIdentity {
        dev: u64::from(info.volume_serial_number),
        ino: (u64::from(info.index_high) << 32) | u64::from(info.index_low),
        size: (u64::from(info.size_high) << 32) | u64::from(info.size_low),
        mtime_ns: i128::from(basic.last_write_time) * 100 - UNIX_EPOCH_NS,
        ctime_ns: i128::from(basic.change_time) * 100 - UNIX_EPOCH_NS,
    })
}
