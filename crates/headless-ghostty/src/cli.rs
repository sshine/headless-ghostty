//! Command-line interface for the `headless-ghostty` binary.

use std::path::PathBuf;

use clap::Parser;

/// Run a terminal program on a PTY, feed its output through Ghostty's VT
/// engine (`libghostty-vt`) and capture a PNG screenshot or JSON snapshot.
///
/// Unlike tmux and VHS, libghostty-vt understands Kitty graphics protocol
/// images and Unicode placeholders, so image previews render in the capture.
#[derive(Debug, Parser)]
#[command(name = "headless-ghostty", version, about)]
pub struct Args {
    /// Terminal width in cells.
    #[arg(long, default_value_t = 120)]
    pub cols: u16,

    /// Terminal height in cells.
    #[arg(long, default_value_t = 40)]
    pub rows: u16,

    /// Cell width in pixels used for screenshot layout and image scaling.
    #[arg(long, default_value_t = 10)]
    pub cell_width: u32,

    /// Cell height in pixels used for screenshot layout and image scaling.
    #[arg(long, default_value_t = 20)]
    pub cell_height: u32,

    /// Font size in pixels for screenshot text.
    #[arg(long, default_value_t = 16.0)]
    pub font_size: f32,

    /// Default background colour as RRGGBB or #RRGGBB.
    #[arg(long, default_value = "#1e1e1e")]
    pub background: String,

    /// Default foreground colour as RRGGBB or #RRGGBB.
    #[arg(long, default_value = "#eeeeee")]
    pub foreground: String,

    /// Working directory for the child command.
    #[arg(long)]
    pub cwd: Option<PathBuf>,

    /// Extra environment variable for the child, repeated as KEY=VALUE.
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub envs: Vec<String>,

    /// Seconds to wait after spawning before running steps.
    #[arg(long, default_value_t = 0.2)]
    pub settle: f64,

    /// Timeout in seconds for each wait step.
    #[arg(long, default_value_t = 15.0)]
    pub timeout: f64,

    /// Scripted step in command order. Repeatable:
    /// wait:REGEX, wait-image:N, send:TEXT, key:NAME, sleep:SECONDS, click:COL,ROW.
    #[arg(long = "step", value_name = "STEP")]
    pub steps: Vec<String>,

    /// Write a PNG screenshot to this path.
    #[arg(short = 'o', long = "output")]
    pub output: Option<PathBuf>,

    /// Write a JSON snapshot to this path.
    #[arg(long = "json")]
    pub json: Option<PathBuf>,

    /// Print the JSON snapshot to stdout.
    #[arg(long = "json-stdout")]
    pub json_stdout: bool,

    /// Fail unless the final snapshot text matches this regex (repeatable).
    #[arg(long = "assert-text", value_name = "REGEX")]
    pub assert_text: Vec<String>,

    /// Fail unless the final snapshot contains this many unique Kitty images.
    #[arg(long = "assert-image-count", value_name = "N")]
    pub assert_image_count: Option<usize>,

    /// Echo child output to stdout as well as feeding the VT engine.
    #[arg(long = "child-stdout")]
    pub child_stdout: bool,

    /// Command and arguments to run.
    #[arg(trailing_var_arg = true, required = true)]
    pub command: Vec<String>,
}
