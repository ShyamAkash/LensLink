//! The Frame Server creates a page-file backed section in session zero.
//! Interactive senders can open it from their own sessions.
#[cfg(windows)]
use std::sync::atomic::{AtomicU64, Ordering::*};
#[cfg(windows)]
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Memory::*, SystemInformation::GetTickCount64},
    },
};

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub const SIZE: usize = WIDTH * HEIGHT * 3 / 2;
#[cfg(windows)]
const NAME: PCWSTR = w!("Global\\LensLink-9444F632-0A5D-46C5-B901-C06D469A1E21");
#[cfg(windows)]
const LOCAL: PCWSTR = w!("Local\\LensLink-4235BE95-15CA-43BC-9316-1A956DA56F7E");
#[cfg(windows)]
const LENGTH: usize = 2 * SIZE + 16;

#[cfg(windows)]
pub struct Channel {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    // Other processes must be able to find the mapping by name for the
    // entire lifetime of the stream, even before the first producer opens it.
    handle: HANDLE,
}
#[cfg(windows)]
impl Channel {
    fn map(handle: HANDLE) -> Result<Self> {
        unsafe {
            let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, LENGTH);
            if view.Value.is_null() {
                let error = Error::from_win32();
                let _ = CloseHandle(handle);
                return Err(error);
            }
            Ok(Self { view, handle })
        }
    }
    pub fn producer() -> Result<Self> {
        unsafe {
            Self::map(
                OpenFileMappingW(FILE_MAP_WRITE.0, false, LOCAL)
                    .or_else(|_| OpenFileMappingW(FILE_MAP_WRITE.0, false, NAME))?,
            )
        }
    }
    pub fn local() -> Result<Self> {
        unsafe {
            Self::map(CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                LENGTH as u32,
                LOCAL,
            )?)
        }
    }
    pub fn consumer() -> Result<Self> {
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;NS)(A;;GRGW;;;IU)"),
                1,
                &mut sd,
                None,
            )?;
            let access = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                Some(&access),
                PAGE_READWRITE,
                0,
                LENGTH as u32,
                NAME,
            );
            LocalFree(Some(HLOCAL(sd.0)));
            Self::map(handle?)
        }
    }
    // The first word is a writer lease. The second holds the publication tick and slot.
    // Atomic payload words keep retries safe even if a sender exits mid-frame.
    fn words(&self) -> &[AtomicU64] {
        unsafe { std::slice::from_raw_parts(self.view.Value.cast(), LENGTH / 8) }
    }
    pub fn publish(&self, frame: &[u8]) {
        let words = self.words();
        let now = unsafe { GetTickCount64() }.max(1);
        let lease = words[0].load(Acquire);
        if lease != 0 && now.saturating_sub(lease) < 1000 {
            return;
        }
        if words[0]
            .compare_exchange(lease, now, AcqRel, Relaxed)
            .is_err()
        {
            return;
        }
        // Always write into the inactive slot so a reader can finish the last frame.
        let slot = 1 - (words[1].load(Acquire) & 1);
        let offset = 2 + slot as usize * SIZE / 8;
        for (word, part) in words[offset..].iter().zip(frame.chunks_exact(8)) {
            word.store(u64::from_ne_bytes(part.try_into().unwrap()), Relaxed);
        }
        words[1].store((now << 1) | slot, Release);
        words[0].store(0, Release);
    }
    pub fn read(&self, frame: &mut [u8]) -> bool {
        let words = self.words();
        for _ in 0..3 {
            let publication = words[1].load(Acquire);
            let tick = publication >> 1;
            if tick == 0 || unsafe { GetTickCount64() }.saturating_sub(tick) > 1500 {
                return false;
            }
            let offset = 2 + (publication as usize & 1) * SIZE / 8;
            for (word, part) in words[offset..].iter().zip(frame.chunks_exact_mut(8)) {
                part.copy_from_slice(&word.load(Relaxed).to_ne_bytes());
            }
            std::sync::atomic::fence(Acquire);
            if words[1].load(Acquire) == publication {
                return true;
            }
        }
        false
    }
}
#[cfg(windows)]
impl Drop for Channel {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}
