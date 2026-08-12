use std::{
    fs::File,
    io::{self, prelude::Read},
    ops::Deref,
};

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
pub fn get_bytes(file: Option<File>) -> Result<impl Deref<Target = [u8]>, String> {
    match file {
        Some(file) => {
            let mmap =
                unsafe { Mmap::map(&file).map_err(|e| format!("failed to mmap file: {e}"))? };
            let _ = mmap.advise(Sequential);
            Ok(Input::Mapped(mmap))
        }
        None => {
            let mut buf = Vec::new();
            io::stdin()
                .lock()
                .read_to_end(&mut buf)
                .map_err(|e| format!("failed to read stdin: {e}"))?;
            Ok(Input::Read(buf))
        }
    }
}
