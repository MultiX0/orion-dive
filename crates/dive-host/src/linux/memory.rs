//! Memory that the server of the screen writes a picture into. It is handed over as a file.

use std::{os::fd::OwnedFd, ptr::null_mut, slice::from_raw_parts};

use anyhow::Result;
use rustix::{fs::{MemfdFlags, ftruncate, memfd_create}, mm::{MapFlags, ProtFlags, mmap, munmap}};

pub struct Memory { at: *mut u8, pub size: usize }

// The pointer is the only owner of its mapping, and nobody writes through it on this side.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

impl Memory {
    pub fn new(size: usize) -> Result<(Self, OwnedFd)> {
        let file = memfd_create("orion-dive screen", MemfdFlags::CLOEXEC)?;
        ftruncate(&file, size as u64)?;
        // SAFETY: a fresh mapping of a file that nobody makes smaller.
        let at = unsafe { mmap(null_mut(), size, ProtFlags::READ, MapFlags::SHARED, &file, 0)? }.cast();
        Ok((Self { at, size }, file))
    }

    /// # Safety
    /// The server may not write to it as long as the bytes are used.
    pub unsafe fn bytes(&self) -> &[u8] { unsafe { from_raw_parts(self.at, self.size) } }
}

impl Drop for Memory {
    // SAFETY: mapped in `new`, and nobody holds a reference into it.
    fn drop(&mut self) { let _ = unsafe { munmap(self.at.cast(), self.size) }; }
}
