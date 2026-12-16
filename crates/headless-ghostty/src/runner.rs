//! PTY runner, scripted steps, assertions and output writing.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use regex::Regex;
use serde::Serialize;

use crate::cli::Args;
use crate::error::{Error, Result};
use crate::render::{Renderer, write_png};
use crate::vt::{Placement, Rgb, Snapshot, VtTerminal};

enum Step {
    Wait(Regex),
    WaitImage(usize),
    Send(Vec<u8>),
    Sleep(Duration),
    Click(u16, u16),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonSnapshot<'a> {
    cols: u16,
    rows: u16,
    text: String,
    cursor: JsonCursor,
    images: Vec<JsonImage>,
    image_count: usize,
    placement_count: usize,
    placements_generation: u64,
    dirty: u32,
    #[serde(skip)]
    _marker: std::marker::PhantomData<&'a ()>,
}

#[derive(Serialize)]
struct JsonCursor {
    x: u16,
    y: u16,
    visible: bool,
    viewport_has_value: bool,
    style: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonImage {
    image_id: u32,
    placement_id: u32,
    layer: i32,
    z: i32,
    kind: &'static str,
    viewport_col: i32,
    viewport_row: i32,
    grid_cols: u32,
    grid_rows: u32,
    cell_offset_x: u32,
    cell_offset_y: u32,
    pixel_width: u32,
    pixel_height: u32,
    source_x: u32,
    source_y: u32,
    source_width: u32,
    source_height: u32,
    image_width: u32,
    image_height: u32,
    image_format: u32,
    image_generation: u64,
}

fn placement_kind(kind: i32) -> &'static str {
    match kind {
        0 => "virtual",
        1 => "relative",
        2 => "fixed",
        _ => "unknown",
    }
}

fn json_image(placement: &Placement, snapshot: &Snapshot) -> JsonImage {
    let image = snapshot.image_data(placement.image_index);
    JsonImage {
        image_id: placement.image_id,
        placement_id: placement.placement_id,
        layer: placement.layer,
        z: placement.z,
        kind: placement_kind(placement.kitty_kind),
        viewport_col: placement.viewport_col,
        viewport_row: placement.viewport_row,
        grid_cols: placement.grid_cols,
        grid_rows: placement.grid_rows,
        cell_offset_x: placement.cell_offset_x,
        cell_offset_y: placement.cell_offset_y,
        pixel_width: placement.pixel_width,
        pixel_height: placement.pixel_height,
        source_x: placement.source_x,
        source_y: placement.source_y,
        source_width: placement.source_width,
        source_height: placement.source_height,
        image_width: image.map(|image| image.width).unwrap_or(0),
        image_height: image.map(|image| image.height).unwrap_or(0),
        image_format: image.map(|image| image.format).unwrap_or(0),
        image_generation: placement.image_generation,
    }
}

fn snapshot_json(snapshot: &Snapshot) -> JsonSnapshot<'static> {
    JsonSnapshot {
        cols: snapshot.cols,
        rows: snapshot.rows,
        text: snapshot.text(),
        cursor: JsonCursor {
            x: snapshot.cursor_x,
            y: snapshot.cursor_y,
            visible: snapshot.cursor_visible,
            viewport_has_value: snapshot.cursor_viewport_has_value,
            style: snapshot.cursor_style,
        },
        images: snapshot
            .placements
            .iter()
            .map(|placement| json_image(placement, snapshot))
            .collect(),
        image_count: snapshot.unique_image_count(),
        placement_count: snapshot.placements.len(),
        placements_generation: snapshot.placements_generation,
        dirty: snapshot.dirty,
        _marker: std::marker::PhantomData,
    }
}

/// Parse a colour string (`RRGGBB` or `#RRGGBB`).
pub fn parse_color(value: &str) -> Result<Rgb> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return Err(Error::Parse(format!(
            "expected RRGGBB colour, got {value:?}"
        )));
    }
    let parse = |start: usize| -> Result<u8> {
        u8::from_str_radix(&hex[start..start + 2], 16)
            .map_err(|_| Error::Parse(format!("invalid colour {value:?}")))
    };
    Ok(Rgb {
        r: parse(0)?,
        g: parse(2)?,
        b: parse(4)?,
    })
}

fn parse_step(raw: &str) -> Result<Step> {
    let (kind, value) = raw
        .split_once(':')
        .ok_or_else(|| Error::Parse(format!("step needs KIND:VALUE, got {raw:?}")))?;
    match kind {
        "wait" => {
            let regex = Regex::new(value)?;
            Ok(Step::Wait(regex))
        }
        "wait-image" => {
            let count = value
                .trim()
                .parse::<usize>()
                .map_err(|_| Error::Parse(format!("wait-image needs a number, got {value:?}")))?;
            Ok(Step::WaitImage(count))
        }
        "send" => Ok(Step::Send(unescape(value)?)),
        "key" => Ok(Step::Send(key_bytes(value.trim())?)),
        "sleep" => {
            let seconds = value
                .trim()
                .parse::<f64>()
                .map_err(|_| Error::Parse(format!("sleep needs seconds, got {value:?}")))?;
            if !seconds.is_finite() || seconds < 0.0 {
                return Err(Error::Parse(format!("invalid sleep duration {value:?}")));
            }
            Ok(Step::Sleep(Duration::from_secs_f64(seconds)))
        }
        "click" => {
            let (col, row) = value
                .trim()
                .split_once(',')
                .ok_or_else(|| Error::Parse(format!("click needs COL,ROW, got {value:?}")))?;
            let col = col
                .trim()
                .parse::<u16>()
                .map_err(|_| Error::Parse(format!("invalid click column {col:?}")))?;
            let row = row
                .trim()
                .parse::<u16>()
                .map_err(|_| Error::Parse(format!("invalid click row {row:?}")))?;
            if col == 0 || row == 0 {
                return Err(Error::Parse("click coordinates are 1-based".to_string()));
            }
            Ok(Step::Click(col, row))
        }
        other => Err(Error::Parse(format!("unknown step kind {other:?}"))),
    }
}

fn unescape(value: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        let Some(next) = chars.next() else {
            out.push(b'\\');
            break;
        };
        match next {
            'r' => out.push(b'\r'),
            'n' => out.push(b'\n'),
            't' => out.push(b'\t'),
            '0' => out.push(0),
            'e' | 'E' => out.push(0x1b),
            '\\' => out.push(b'\\'),
            'x' => {
                let mut hex = String::new();
                for _ in 0..2 {
                    if let Some(digit) = chars.next() {
                        hex.push(digit);
                    }
                }
                let byte = u8::from_str_radix(&hex, 16)
                    .map_err(|_| Error::Parse(format!("invalid hex escape \\x{hex}")))?;
                out.push(byte);
            }
            other => {
                out.push(b'\\');
                let mut buf = [0u8; 4];
                out.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    Ok(out)
}

fn key_bytes(name: &str) -> Result<Vec<u8>> {
    let bytes: &[u8] = match name {
        "Enter" | "Return" => b"\r",
        "Esc" | "Escape" => b"\x1b",
        "Tab" => b"\t",
        "Backspace" => b"\x7f",
        "Space" => b" ",
        "Up" => b"\x1b[A",
        "Down" => b"\x1b[B",
        "Right" => b"\x1b[C",
        "Left" => b"\x1b[D",
        "Home" => b"\x1b[H",
        "End" => b"\x1b[F",
        "PageUp" => b"\x1b[5~",
        "PageDown" => b"\x1b[6~",
        "Delete" => b"\x1b[3~",
        "Ctrl-C" | "C-c" => b"\x03",
        "Ctrl-V" | "C-v" => b"\x16",
        "Ctrl-Y" | "C-y" => b"\x19",
        "Ctrl-U" | "C-u" => b"\x15",
        "Ctrl-L" | "C-l" => b"\x0c",
        "Ctrl-A" | "C-a" => b"\x01",
        "Ctrl-D" | "C-d" => b"\x04",
        _ => {
            if let Some(rest) = name
                .strip_prefix("Ctrl-")
                .or_else(|| name.strip_prefix("C-"))
                && rest.len() == 1
            {
                let ch = rest.chars().next().unwrap_or('a');
                let byte = (ch.to_ascii_lowercase() as u8) & 0x1f;
                return Ok(vec![byte]);
            }
            if name.chars().count() == 1 {
                return Ok(name.as_bytes().to_vec());
            }
            return Err(Error::Parse(format!("unknown key name {name:?}")));
        }
    };
    Ok(bytes.to_vec())
}

/// Run the child, apply scripted steps, then write the requested outputs.
pub fn run(args: Args) -> Result<()> {
    if args.command.is_empty() {
        return Err(Error::Parse("no command given".to_string()));
    }
    if args.timeout <= 0.0 || !args.timeout.is_finite() {
        return Err(Error::Parse("--timeout must be positive".to_string()));
    }
    if args.cols == 0 || args.rows == 0 {
        return Err(Error::Parse("terminal size must be non-zero".to_string()));
    }
    let background = parse_color(&args.background)?;
    let foreground = parse_color(&args.foreground)?;
    let steps: Vec<Step> = args
        .steps
        .iter()
        .map(|raw| parse_step(raw))
        .collect::<Result<_>>()?;
    let assert_text: Vec<Regex> = args
        .assert_text
        .iter()
        .map(|pattern| Regex::new(pattern).map_err(Error::from))
        .collect::<Result<_>>()?;

    let pty_system = native_pty_system();
    let pty_size = PtySize {
        rows: args.rows,
        cols: args.cols,
        pixel_width: u16::try_from(u32::from(args.cols).saturating_mul(args.cell_width))
            .unwrap_or(u16::MAX),
        pixel_height: u16::try_from(u32::from(args.rows).saturating_mul(args.cell_height))
            .unwrap_or(u16::MAX),
    };
    let pair = pty_system
        .openpty(pty_size)
        .map_err(|error| Error::Pty(error.to_string()))?;
    let _ = pair.master.resize(pty_size);

    let mut command = CommandBuilder::new(&args.command[0]);
    if args.command.len() > 1 {
        command.args(&args.command[1..]);
    }
    if let Some(cwd) = &args.cwd {
        command.cwd(cwd);
    }
    command.env("TERM", "xterm-ghostty");
    command.env("TERM_PROGRAM", "ghostty");
    command.env("COLORTERM", "truecolor");
    command.env("GHOSTTY_RESOURCES_DIR", "/headless-ghostty");
    for entry in &args.envs {
        let (key, value) = entry
            .split_once('=')
            .ok_or_else(|| Error::Parse(format!("--env needs KEY=VALUE, got {entry:?}")))?;
        command.env(key, value);
    }

    let mut child = pair
        .slave
        .spawn_command(command)
        .map_err(|error| Error::Pty(error.to_string()))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|error| Error::Pty(error.to_string()))?;
    let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(
        pair.master
            .take_writer()
            .map_err(|error| Error::Pty(error.to_string()))?,
    ));
    let mut terminal = VtTerminal::new(
        args.cols,
        args.rows,
        args.cell_width,
        args.cell_height,
        background,
        foreground,
        Arc::clone(&writer),
    )?;

    let (tx, rx) = mpsc::channel::<Option<Vec<u8>>>();
    let _reader_thread = thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => {
                    let _ = tx.send(None);
                    break;
                }
                Ok(len) => {
                    if tx.send(Some(buffer[..len].to_vec())).is_err() {
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = tx.send(None);
                    break;
                }
            }
        }
    });

    let mut eof = false;
    let settle = Duration::from_secs_f64(args.settle.max(0.0));
    let outcome = (|| -> Result<()> {
        pump_for(
            &mut terminal,
            &rx,
            &mut eof,
            settle,
            args.child_stdout,
            &mut child,
        );

        for step in &steps {
            match step {
                Step::Wait(regex) => {
                    let deadline = Instant::now() + Duration::from_secs_f64(args.timeout);
                    loop {
                        pump_available(&mut terminal, &rx, &mut eof, args.child_stdout);
                        let snapshot = terminal.snapshot()?;
                        if regex.is_match(&snapshot.text()) {
                            break;
                        }
                        if Instant::now() >= deadline {
                            return Err(Error::Timeout {
                                seconds: args.timeout,
                                what: format!("regex {regex}"),
                            });
                        }
                        pump_one(
                            &mut terminal,
                            &rx,
                            &mut eof,
                            Duration::from_millis(25),
                            args.child_stdout,
                        );
                    }
                }
                Step::WaitImage(count) => {
                    let deadline = Instant::now() + Duration::from_secs_f64(args.timeout);
                    loop {
                        pump_available(&mut terminal, &rx, &mut eof, args.child_stdout);
                        let snapshot = terminal.snapshot()?;
                        if snapshot.unique_image_count() >= *count {
                            break;
                        }
                        if Instant::now() >= deadline {
                            return Err(Error::Timeout {
                                seconds: args.timeout,
                                what: format!("{count} image(s)"),
                            });
                        }
                        pump_one(
                            &mut terminal,
                            &rx,
                            &mut eof,
                            Duration::from_millis(25),
                            args.child_stdout,
                        );
                    }
                }
                Step::Send(bytes) => {
                    let mut writer = writer
                        .lock()
                        .map_err(|_| Error::Other("PTY writer lock poisoned".to_string()))?;
                    writer.write_all(bytes)?;
                    writer.flush()?;
                }
                Step::Sleep(duration) => {
                    pump_for(
                        &mut terminal,
                        &rx,
                        &mut eof,
                        *duration,
                        args.child_stdout,
                        &mut child,
                    );
                }
                Step::Click(col, row) => {
                    let press = format!("\x1b[<0;{};{}M", col, row);
                    let release = format!("\x1b[<0;{};{}m", col, row);
                    let mut writer = writer
                        .lock()
                        .map_err(|_| Error::Other("PTY writer lock poisoned".to_string()))?;
                    writer.write_all(press.as_bytes())?;
                    writer.write_all(release.as_bytes())?;
                    writer.flush()?;
                }
            }
        }

        // Drain whatever the child already produced before the final capture.
        pump_available(&mut terminal, &rx, &mut eof, args.child_stdout);
        let snapshot = terminal.snapshot()?;
        let text = snapshot.text();
        for regex in &assert_text {
            if !regex.is_match(&text) {
                return Err(Error::Assertion(format!(
                    "text did not match {regex:?}\n{text}"
                )));
            }
        }
        if let Some(expected) = args.assert_image_count {
            let actual = snapshot.unique_image_count();
            if actual != expected {
                return Err(Error::Assertion(format!(
                    "expected {expected} unique image(s), got {actual}"
                )));
            }
        }

        if let Some(output) = &args.output {
            let mut renderer = Renderer::new(args.cell_width, args.cell_height, args.font_size)?;
            let image = renderer.render(&snapshot)?;
            write_png(output, &image)?;
        }
        let json = snapshot_json(&snapshot);
        if let Some(path) = &args.json {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, serde_json::to_string_pretty(&json)?)?;
        }
        if args.json_stdout {
            println!("{}", serde_json::to_string_pretty(&json)?);
        }
        Ok(())
    })();

    let _ = child.kill();
    let _ = child.wait();
    outcome
}

fn pump_available(
    terminal: &mut VtTerminal,
    rx: &mpsc::Receiver<Option<Vec<u8>>>,
    eof: &mut bool,
    child_stdout: bool,
) {
    while let Ok(message) = rx.try_recv() {
        match message {
            Some(chunk) => {
                terminal.write(&chunk);
                if child_stdout {
                    let _ = std::io::stdout().write_all(&chunk);
                }
            }
            None => *eof = true,
        }
    }
}

fn pump_one(
    terminal: &mut VtTerminal,
    rx: &mpsc::Receiver<Option<Vec<u8>>>,
    eof: &mut bool,
    timeout: Duration,
    child_stdout: bool,
) {
    match rx.recv_timeout(timeout) {
        Ok(Some(chunk)) => {
            terminal.write(&chunk);
            if child_stdout {
                let _ = std::io::stdout().write_all(&chunk);
            }
        }
        Ok(None) => *eof = true,
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => *eof = true,
    }
    pump_available(terminal, rx, eof, child_stdout);
}

fn pump_for(
    terminal: &mut VtTerminal,
    rx: &mpsc::Receiver<Option<Vec<u8>>>,
    eof: &mut bool,
    duration: Duration,
    child_stdout: bool,
    child: &mut Box<dyn portable_pty::Child + Send + Sync>,
) {
    let deadline = Instant::now() + duration;
    let mut exited = false;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        pump_one(
            terminal,
            rx,
            eof,
            remaining.min(Duration::from_millis(25)),
            child_stdout,
        );
        if !exited && let Ok(Some(_)) = child.try_wait() {
            exited = true;
        }
    }
    pump_available(terminal, rx, eof, child_stdout);
}

#[allow(dead_code)]
fn _unused(path: &Path, map: &HashMap<String, String>) {
    let _ = (path, map);
}
