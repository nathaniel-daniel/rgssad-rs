use anyhow::bail;
use anyhow::ensure;
use anyhow::Context;
use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;
use walkdir::WalkDir;

use super::keys::KeysFile;
use super::keys::KEYS_FILE_NAME;

/// The archive version
#[derive(Debug, Copy, Clone, Hash, PartialEq, Eq)]
pub enum Version {
    V1,
    V3,
}

impl Version {
    pub fn is_v3(self) -> bool {
        matches!(self, Self::V3)
    }

    /// Create a version from an extension, if possible.
    ///
    /// The extension should be lower case.
    pub fn from_extension(input: &str) -> Option<Self> {
        match input {
            "rgssad" | "rgss2a" => Some(Self::V1),
            "rgss3a" => Some(Self::V3),
            _ => None,
        }
    }
}

impl FromStr for Version {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.to_lowercase();

        if let Some(version) = Self::from_extension(input.as_str()) {
            return Ok(version);
        }

        match input.as_str() {
            "1" | "xp" | "vx" => Ok(Self::V1),
            "3" | "vx-ace" | "vx ace" | "vxace" | "ace" => Ok(Self::V3),
            _ => bail!("unknown version \"{input}\". Try \"xp\" or \"vx-ace\""),
        }
    }
}

#[derive(Debug, argh::FromArgs)]
#[argh(
    subcommand,
    name = "pack",
    description = "pack a directory into an archive"
)]
pub struct Options {
    #[argh(positional, description = "the path to the folder to pack")]
    pub input: PathBuf,

    #[argh(positional, description = "the output file path")]
    pub output: PathBuf,

    #[argh(option, description = "the archive version")]
    pub version: Option<Version>,
}

pub fn exec(options: Options) -> anyhow::Result<()> {
    let version = match options.version {
        Some(version) => version,
        None => {
            let extension = options
                .output
                .extension()
                .map(|extension| {
                    extension
                        .to_str()
                        .context("output extension is not valid unicode")
                })
                .transpose()?
                .and_then(|extension| {
                    let extension = extension.to_lowercase();
                    Version::from_extension(extension.as_str())
                });
            extension.context(
                "failed to determine archive version. Use the --version flag to specify it",
            )?
        }
    };

    if version.is_v3() {
        println!("Warning: This archive format cannot be round-tripped.");
    }

    let keys_file_path = options.input.join(KEYS_FILE_NAME);
    let keys_file = if version.is_v3() {
        KeysFile::load(&keys_file_path)?
    } else {
        None
    };
    let key = keys_file
        .as_ref()
        .and_then(|file| file.archive_key)
        .map(|key| key.0);

    let mut output_file = File::options()
        .create_new(true)
        .write(true)
        .open(&options.output)
        .with_context(|| format!("failed to open \"{}\"", options.output.display()))?;
    let mut archive = Archive::new(version, &mut output_file, key)?;

    let mut file_entries: Vec<_> = WalkDir::new(&options.input)
        .into_iter()
        .filter_map(|file_entry| {
            let file_entry = match file_entry {
                Ok(file_entry) => file_entry,
                Err(error) => return Some(Err(anyhow::Error::from(error))),
            };
            let file_type = file_entry.file_type();
            let path = file_entry.path().to_path_buf();

            if file_type.is_dir() {
                return None;
            }

            if version.is_v3() && file_entry.relative_path() == KEYS_FILE_NAME {
                return None;
            }

            let result = (|| {
                let relative_path =
                    create_relative_path(&options.input, &path).with_context(|| {
                        format!("failed to create relative path from \"{}\"", path.display())
                    })?;

                let file_metadata = file_entry.metadata().with_context(|| {
                    format!("failed to get metadata for \"{}\"", path.display())
                })?;
                let file_size = u32::try_from(file_metadata.len())
                    .with_context(|| format!("file \"{}\" is too large", path.display()))?;

                anyhow::Ok((path, relative_path, file_size))
            })();

            Some(result)
        })
        .collect::<Result<_, _>>()?;

    // The RGSS3 engine stores files in Windows filesystem order,
    // which is case-insensitive using uppercase collation.
    //
    // I haven't tested older engines yet.
    file_entries.sort_by(|a, b| compare_paths_windows(&a.0, &b.0));

    for (_path, relative_path, file_size) in file_entries.iter().cloned() {
        let file_key = keys_file
            .as_ref()
            .and_then(|sidecar| sidecar.file_keys.get(&relative_path))
            .map(|key| key.0);

        archive.add_file(relative_path, file_size, file_key)?;
    }
    archive.write_file_headers()?;

    for (path, relative_path, _file_size) in file_entries.into_iter() {
        println!("Packing \"{relative_path}\"");

        let mut file =
            File::open(&path).with_context(|| format!("failed to open \"{}\"", path.display()))?;

        archive.write_file_data(&relative_path, &mut file)?;
    }
    archive.finish()?;

    output_file.sync_all()?;

    Ok(())
}

/// Compare paths using case-insensitive ordering in the same way the Windows filesystem does.
///
/// Only ASCII is folded; other bytes are compared as-is.
fn compare_paths_windows(a: &Path, b: &Path) -> std::cmp::Ordering {
    fn fold(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
        bytes.iter().map(|byte| byte.to_ascii_uppercase())
    }

    let a = a.as_os_str().as_encoded_bytes();
    let b = b.as_os_str().as_encoded_bytes();

    fold(a).cmp(fold(b)).then_with(|| a.cmp(b))
}

fn create_relative_path(input_path: &Path, file_path: &Path) -> anyhow::Result<String> {
    let relative_path = file_path
        .strip_prefix(input_path)
        .context("failed to strip base path")?;

    let relative_path = relative_path
        .to_str()
        .context("path contains invalid unicode")?;

    // Force windows-style paths.
    let relative_path = relative_path.replace('/', "\\");

    Ok(relative_path)
}

#[derive(Debug)]
enum Archive<W> {
    V1 {
        writer: rgssad::Writer<W>,
        files: Vec<(String, u32)>,
        index: usize,
    },
    V3 {
        writer: rgssad::Writer3<W>,
        files: Vec<(String, u32, u32)>,
        index: usize,
    },
}

impl<W> Archive<W>
where
    W: Write,
{
    fn new(version: Version, writer: W, key: Option<u32>) -> anyhow::Result<Self> {
        match version {
            Version::V1 => {
                ensure!(key.is_none(), "Key cannot currently be set for V1 archives");

                let mut writer = rgssad::Writer::new(writer);
                writer.write_header()?;

                Ok(Self::V1 {
                    writer,
                    files: Vec::new(),
                    index: 0,
                })
            }
            Version::V3 => {
                let key = key.context("No archive key found")?;

                let mut writer = rgssad::Writer3::new(writer, key);
                writer.write_header()?;

                Ok(Self::V3 {
                    writer,
                    files: Vec::new(),
                    index: 0,
                })
            }
        }
    }

    fn add_file(
        &mut self,
        file_name: String,
        file_size: u32,
        file_key: Option<u32>,
    ) -> anyhow::Result<()> {
        match self {
            Self::V1 { files, .. } => files.push((file_name, file_size)),
            Self::V3 { writer, files, .. } => {
                let file_key = file_key.context("Missing file key")?;
                writer.add_file(file_name.clone(), file_size, file_key)?;
                files.push((file_name, file_size, file_key));
            }
        }

        Ok(())
    }

    fn write_file_headers(&mut self) -> anyhow::Result<()> {
        match self {
            Self::V1 { .. } => {}
            Self::V3 { writer, .. } => writer.write_file_headers()?,
        }

        Ok(())
    }

    fn write_file_data<R>(&mut self, file_name: &str, reader: R) -> anyhow::Result<()>
    where
        R: Read,
    {
        match self {
            Self::V1 {
                writer,
                files,
                index,
            } => {
                let (expected_file_name, file_size) =
                    files.get(*index).context("File index out of bounds")?;
                ensure!(
                    expected_file_name == file_name,
                    "Expected file \"{expected_file_name}\", got \"{file_name}\""
                );

                writer.write_file(file_name, *file_size, reader)?;

                *index += 1;

                Ok(())
            }
            Self::V3 {
                writer,
                files,
                index,
            } => {
                let (expected_file_name, _file_size, _file_key) =
                    files.get(*index).context("File index out of bounds")?;
                ensure!(
                    expected_file_name == file_name,
                    "Expected file \"{expected_file_name}\", got \"{file_name}\""
                );

                writer.write_file_data(*index, reader)?;

                *index += 1;

                Ok(())
            }
        }
    }

    fn finish(&mut self) -> anyhow::Result<()> {
        match self {
            Self::V1 { writer, .. } => writer.finish()?,
            Self::V3 { writer, .. } => writer.finish()?,
        }

        Ok(())
    }
}
