use std::sync::LazyLock;

use erechnung_core::domain::LayoutPreset;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use crate::error::{RenderError, Result};
use crate::layout::{logo_file_name, read_asset};

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

static BUNDLED_FONTS: LazyLock<Vec<Font>> = LazyLock::new(|| {
    [
        include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf").as_slice(),
        include_bytes!("../../../assets/fonts/LiberationSans-Bold.ttf").as_slice(),
    ]
    .into_iter()
    .flat_map(|data| Font::iter(Bytes::new(data)))
    .collect()
});

static TEMPLATE: LazyLock<Source> = LazyLock::new(|| {
    Source::new(
        file_id("din5008.typ"),
        include_str!("../templates/din5008.typ").to_string(),
    )
});

fn file_id(name: &str) -> FileId {
    let path = VirtualPath::new(name).expect("internal file names are valid virtual paths");
    RootedPath::new(VirtualRoot::Project, path).intern()
}

/// In-memory Typst environment: one internal template plus explicitly supplied files.
/// It never resolves packages, system fonts, or paths on disk.
pub(crate) struct InvoiceWorld {
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    files: Vec<(FileId, Bytes)>,
}

impl InvoiceWorld {
    pub(crate) fn new(preset: &LayoutPreset, data: Vec<u8>, xml: Option<(&str, Vec<u8>)>) -> Result<Self> {
        let mut fonts = BUNDLED_FONTS.clone();
        for path in [&preset.font_regular_path, &preset.font_bold_path].into_iter().flatten() {
            let bytes = Bytes::new(read_asset("font", path)?);
            let before = fonts.len();
            fonts.extend(Font::iter(bytes));
            if fonts.len() == before {
                return Err(RenderError::InvalidLayout {
                    field: "font_regular_path/font_bold_path",
                    reason: format!("'{path}' is not a usable TTF/OTF font"),
                });
            }
        }

        let book = FontBook::from_fonts(&fonts);
        if !book.contains_family(&preset.font_family.to_lowercase()) {
            let available: Vec<_> = book.families().map(|(name, _)| name).collect();
            return Err(RenderError::InvalidLayout {
                field: "font_family",
                reason: format!(
                    "'{}' is not loaded (available: {})",
                    preset.font_family,
                    available.join(", ")
                ),
            });
        }

        let mut files = vec![(file_id("data.json"), Bytes::new(data))];
        if let Some(path) = &preset.logo_path {
            let logo = read_asset("logo", path)?;
            files.push((file_id(logo_file_name(path)?), Bytes::new(logo)));
        }
        if let Some((name, xml)) = xml {
            files.push((file_id(name), Bytes::new(xml)));
        }

        Ok(Self {
            book: LazyHash::new(book),
            fonts,
            files,
        })
    }
}

impl World for InvoiceWorld {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        TEMPLATE.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == TEMPLATE.id() {
            Ok(TEMPLATE.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files
            .iter()
            .find(|(file, _)| *file == id)
            .map(|(_, bytes)| bytes.clone())
            .ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}
