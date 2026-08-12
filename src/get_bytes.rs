use std::{fs::File, io::{self, prelude::Read}, ops::Deref};

use memmap2::{Advice::Sequential, Mmap};

/// The input bytes, either memory-mapped from a file or read from stdin.
enum Input {
    Mapped(Mmap),
    Read(Vec<u8>),
}

impl Deref for Input {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Input::Mapped(m) => m,
            Input::Read(v) => v,
        }
    }
}

/// Returns the input bytes, either by memory-mapping the given file or by
/// reading everything from stdin when no file was provided.
pub fn get_bytes(file: Option<File>) -> impl Deref<Target = [u8]> {
    match file {
        Some(file) => {
            let mmap = unsafe { Mmap::map(&file).expect("failed to mmap file") };
            let _ = mmap.advise(Sequential);
            Input::Mapped(mmap)
        }
        None => {
            let mut buf = Vec::new();
            let stdin = io::stdin();
            stdin
                .lock()
                .read_to_end(&mut buf)
                .expect("failed to read stdin");
            Input::Read(buf)
        }
    }
}
