use super::*;
use std::fs;
use std::path::PathBuf;

const PDF: &[u8] = b"%PDF-1.7\nsample\n%%EOF\n";
const HASH: &str = "f7178b1cb3a0aad922a01ce7a1dec5be17c23afa4ec3ab027d28d61b00834c9f";
const REL: &str = "2026/2026-07-01_o2-work_001234.pdf";
const OTHER: &[u8] = b"%PDF-1.7\nother\n%%EOF\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("invoice2mail-archive-{}", rand::random::<u128>()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn root(&self) -> PathBuf {
        self.0.join("archive")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn original_bytes_and_checksum_survive_publication_and_recovery() -> Result<()> {
    let f = Fixture::new();
    let root = f.root();
    let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
    assert_eq!(relative_path(date, "o2-work", "001234")?, REL);
    assert_eq!(publish(&root, REL, PDF)?, Publication::Created(HASH.into()));
    assert_eq!(verified_bytes(&root, REL, HASH)?, PDF);
    assert_eq!(
        publish(&root, REL, PDF)?,
        Publication::Identical(HASH.into())
    );
    assert_eq!(publish(&root, REL, OTHER)?, Publication::Conflict);
    assert_eq!(fs::read(root.join(REL))?, PDF);
    assert_eq!(fs::read_dir(root.join("2026"))?.count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [root.clone(), root.join("2026"), root.join(REL)] {
            assert_eq!(fs::metadata(path)?.permissions().mode() & 0o077, 0);
        }
    }
    fs::write(root.join(REL), OTHER)?;
    assert!(verified_bytes(&root, REL, HASH).is_err());
    fs::remove_file(root.join(REL))?;
    assert!(verified_bytes(&root, REL, HASH).is_err());
    Ok(())
}

#[test]
fn pdf_checks_precede_writes_and_enforce_exact_tail_boundary() {
    let f = Fixture::new();
    for invalid in [
        b"".as_slice(),
        b"<html>%%EOF",
        b"%PDF-1.7\ntruncated",
        b"data%PDF-1.7\n%%EOF",
    ] {
        assert!(publish(&f.root(), REL, invalid).is_err());
    }
    assert!(!f.root().exists());
    let mut boundary = b"%PDF-1.7\n%%EOF".to_vec();
    boundary.extend([0; 1019]);
    assert!(validate(&boundary).is_ok());
    boundary.push(0);
    assert!(validate(&boundary).is_err());
}

#[test]
fn unsafe_numbers_cannot_escape_or_replace_another_document() -> Result<()> {
    let f = Fixture::new();
    let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
    assert!(relative_path(date, "../bad", "1").is_err());
    let path = relative_path(date, "work", r"0/1\2:3")?;
    assert_eq!(path, "2026/2026-07-01_work_0_1_2_3.pdf");
    let other = relative_path(date, "work", "0_1_2_3")?;
    publish(&f.root(), &path, PDF)?;
    assert_eq!(publish(&f.root(), &other, OTHER)?, Publication::Conflict);
    for bad in [
        "../outside.pdf",
        "/2026/file.pdf",
        "2026/../other.pdf",
        "2025/2026-07-01_work_1.pdf",
        r"2026/2026-07-01_work_..\outside.pdf",
        "2026/2026-07-01_work_a:b.pdf",
        "2026/2026-07-01_work_1.pdf/extra.pdf",
    ] {
        assert!(publish(&f.root(), bad, PDF).is_err());
        assert!(verified_bytes(&f.root(), bad, HASH).is_err());
    }
    Ok(())
}

#[test]
fn interrupted_write_never_publishes_and_only_removes_owned_temp() -> Result<()> {
    let f = Fixture::new();
    let (year, name) = location(&f.root(), REL, true)?;
    let unrelated = f.root().join("2026/.invoice2mail-unrelated.tmp");
    fs::write(&unrelated, b"keep")?;
    let result = stage(&year, name, |file| {
        file.write_all(&PDF[..5])?;
        assert!(!f.root().join(REL).exists());
        Err(io::Error::other("simulated write failure"))
    });
    assert!(result.is_err());
    assert!(!f.root().join(REL).exists());
    assert_eq!(fs::read_dir(f.root().join("2026"))?.count(), 1);
    assert_eq!(fs::read(unrelated)?, b"keep");
    Ok(())
}

#[test]
fn concurrent_creator_wins_without_overwrite() -> Result<()> {
    let f = Fixture::new();
    let (year, name) = location(&f.root(), REL, true)?;
    let path = f.root().join(REL);
    let linked = stage(&year, name, |file| {
        file.write_all(PDF)?;
        File::create_new(&path)?.write_all(OTHER)
    })?;
    assert!(!linked);
    assert_eq!(fs::read(&path)?, OTHER);
    assert_eq!(fs::read_dir(f.root().join("2026"))?.count(), 1);
    Ok(())
}

#[cfg(unix)]
#[test]
fn rejects_redirected_root_year_and_invoice() -> Result<()> {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let root = f.root();
    let outside = f.0.join("outside");
    fs::create_dir(&outside)?;
    symlink(&outside, &root)?;
    assert!(publish(&root, REL, PDF).is_err());
    assert!(publish(&root.join(""), REL, PDF).is_err());
    fs::remove_file(&root)?;
    fs::create_dir(&root)?;
    symlink(&outside, root.join("2026"))?;
    assert!(publish(&root, REL, PDF).is_err());
    assert_eq!(fs::read_dir(&outside)?.count(), 0);
    fs::remove_file(root.join("2026"))?;
    fs::create_dir(root.join("2026"))?;
    let target = outside.join("test.pdf");
    fs::write(&target, PDF)?;
    symlink(&target, root.join(REL))?;
    assert!(verified_bytes(&root, REL, HASH).is_err());
    assert!(publish(&root, REL, PDF).is_err());
    assert_eq!(fs::read(target)?, PDF);
    Ok(())
}
