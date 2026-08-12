pub mod get_bytes;
pub mod scan;

pub struct Config {
    pub open: String,
    pub close: String,
    pub file: Option<std::path::PathBuf>,
    pub line_comments: Vec<String>,
    pub comments: Vec<(String, String)>,
    pub nested_comments: bool,
    pub use_memmem: bool,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub verbose: bool,
}
