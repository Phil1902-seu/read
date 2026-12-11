use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BookFormat {
    Epub,
    Txt,
    /// ZIP-packaged image comic (`.cbz`).
    #[serde(rename = "cbz")]
    Comic,
}

impl BookFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "epub" => Some(Self::Epub),
            "txt" => Some(Self::Txt),
            "cbz" => Some(Self::Comic),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Txt => "txt",
            Self::Comic => "cbz",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterInfo {
    pub index: usize,
    pub title: String,
    /// Relative href for EPUB or UTF-8/file byte offset string for TXT.
    pub locator: String,
    pub byte_offset: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookMetadata {
    pub fingerprint: String,
    pub format: BookFormat,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub file_size: u64,
    pub has_cover: bool,
    pub chapters: Vec<ChapterInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum InlineRun {
    Text(String),
    Bold(String),
    Italic(String),
    Link { text: String, href: String },
}

impl InlineRun {
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Bold(text) | Self::Italic(text) => text,
            Self::Link { text, .. } => text,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ContentBlock {
    Heading {
        level: u8,
        text: String,
        source_offset: u64,
    },
    Paragraph {
        runs: Vec<InlineRun>,
        source_offset: u64,
    },
    Image {
        resource_path: String,
        alt: Option<String>,
        source_offset: u64,
    },
    Separator {
        source_offset: u64,
    },
}

impl ContentBlock {
    pub fn source_offset(&self) -> u64 {
        match self {
            Self::Heading { source_offset, .. }
            | Self::Paragraph { source_offset, .. }
            | Self::Image { source_offset, .. }
            | Self::Separator { source_offset } => *source_offset,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChapterDocument {
    pub chapter_index: usize,
    pub title: String,
    pub blocks: Vec<ContentBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum PositionAnchor {
    Epub {
        spine_index: usize,
        href: String,
        cfi: Option<String>,
        char_offset: usize,
        progress: f64,
    },
    Txt {
        byte_offset: u64,
        chapter_index: Option<usize>,
        chapter_title: Option<String>,
        progress: f64,
    },
    /// Anchor inside a CBZ comic, addressed by page index in natural order.
    Comic {
        page_index: usize,
        page_locator: Option<String>,
        progress: f64,
    },
}

impl PositionAnchor {
    pub fn progress(&self) -> f64 {
        match self {
            Self::Epub { progress, .. }
            | Self::Txt { progress, .. }
            | Self::Comic { progress, .. } => *progress,
        }
    }
}
