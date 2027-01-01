use std::fs::{DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use rustix::fs::{self, AtFlags, Mode, OFlags};

pub(super) struct Year(File);

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn create_root(root: &Path) -> io::Result<()> {
    if root.try_exists()? {
        return Ok(());
    }
    let parent = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
    create_root(parent)?;
    match DirBuilder::new().mode(0o700).create(root) {
        Ok(()) => File::open(parent)?.sync_all(),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

impl Year {
    pub fn open(root: &Path, year: &str, create: bool) -> io::Result<Self> {
        if create {
            create_root(root)?;
        }
        let root = fs::open(root, DIR, Mode::empty())?;
        if create {
            match fs::mkdirat(&root, year, Mode::from_raw_mode(0o700)) {
                Ok(()) => fs::fsync(&root)?,
                Err(rustix::io::Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(Self(fs::openat(root, year, DIR, Mode::empty())?.into()))
    }

    pub fn create(&self, name: &str) -> io::Result<File> {
        Ok(fs::openat(
            &self.0,
            name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?
        .into())
    }

    pub fn read(&self, name: &str) -> io::Result<File> {
        let file: File = fs::openat(
            &self.0,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into();
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }

    pub fn link(&self, temp: &str, name: &str) -> io::Result<()> {
        Ok(fs::linkat(&self.0, temp, &self.0, name, AtFlags::empty())?)
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        Ok(fs::unlinkat(&self.0, name, AtFlags::empty())?)
    }

    pub fn sync(&self) -> io::Result<()> {
        self.0.sync_all()
    }
}
