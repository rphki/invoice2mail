use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
const OPEN_REPARSE_POINT: u32 = 0x00200000;
const BACKUP_SEMANTICS: u32 = 0x02000000;
const REPARSE_POINT: u32 = 0x400;

// Keep both directories open without FILE_SHARE_DELETE until all work finishes.
pub(super) struct Year {
    _root: File,
    _year: File,
    path: PathBuf,
}

fn checked_open(path: &Path, directory: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .custom_flags(OPEN_REPARSE_POINT | if directory { BACKUP_SEMANTICS } else { 0 })
        .open(path)?;
    let meta = file.metadata()?;
    if meta.file_attributes() & REPARSE_POINT != 0
        || (if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        })
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}

impl Year {
    pub fn open(root: &Path, year: &str, create: bool) -> io::Result<Self> {
        if create {
            fs::create_dir_all(root)?;
        }
        let handle = checked_open(root, true)?;
        let path = root.join(year);
        if create {
            fs::create_dir_all(&path)?;
        }
        Ok(Self {
            _root: handle,
            _year: checked_open(&path, true)?,
            path,
        })
    }

    pub fn create(&self, name: &str) -> io::Result<File> {
        File::create_new(self.path.join(name))
    }

    pub fn read(&self, name: &str) -> io::Result<File> {
        checked_open(&self.path.join(name), false)
    }

    pub fn link(&self, temp: &str, name: &str) -> io::Result<()> {
        fs::hard_link(self.path.join(temp), self.path.join(name))
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path.join(name))
    }

    pub fn sync(&self) -> io::Result<()> {
        // Windows has no portable directory fsync equivalent.
        Ok(())
    }
}
