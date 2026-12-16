//! End-to-end captures of the headless Ghostty runner.

use std::fs;
use std::io::BufReader;
use std::path::Path;
use std::process::Command;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_headless-ghostty"))
}

fn decode_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = fs::File::open(path).expect("open PNG");
    let decoder = png::Decoder::new(BufReader::new(file));
    let mut reader = decoder.read_info().expect("PNG header");
    let mut buffer = vec![0u8; reader.output_buffer_size().expect("buffer size")];
    let info = reader.next_frame(&mut buffer).expect("PNG frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width, info.height, buffer)
}

#[test]
fn captures_text_dimensions_and_cursor() {
    let dir = tempfile::tempdir().expect("tempdir");
    let png_path = dir.path().join("shot.png");
    let json_path = dir.path().join("shot.json");
    let output = binary()
        .args([
            "--cols",
            "24",
            "--rows",
            "6",
            "--cell-width",
            "10",
            "--cell-height",
            "20",
            "--output",
        ])
        .arg(&png_path)
        .arg("--json")
        .arg(&json_path)
        .arg("--step")
        .arg("sleep:0.2")
        .args([
            "--",
            "/bin/sh",
            "-c",
            "printf 'hello world\\r\\n\\033[31mred line\\033[0m\\r\\n'",
        ])
        .output()
        .expect("run headless-ghostty");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(&json_path).expect("read JSON")).expect("parse JSON");
    assert_eq!(json["text"], "hello world\nred line\n\n\n\n");
    assert_eq!(json["cols"], 24);
    assert_eq!(json["rows"], 6);
    assert_eq!(json["cursor"]["visible"], true);
    assert_eq!(json["imageCount"], 0);

    let (width, height, pixels) = decode_png(&png_path);
    assert_eq!((width, height), (240, 120));
    // "red line" is row 1 and starts at column 0; its first glyph's
    // antialiased pixels should contain red.
    let mut red_seen = false;
    for y in 20..40 {
        for x in 0..80 {
            let index = (y * width as usize + x) * 4;
            let (r, g, b, _) = (
                pixels[index],
                pixels[index + 1],
                pixels[index + 2],
                pixels[index + 3],
            );
            if r > 180 && g < 120 && b < 120 {
                red_seen = true;
            }
        }
    }
    assert!(red_seen, "rendered PNG should contain the red text");
}

#[test]
fn renders_kitty_unicode_placeholder_images_into_png() {
    let dir = tempfile::tempdir().expect("tempdir");
    let script = dir.path().join("child.sh");
    // A 1x1 red PNG (the same fixture as Ghostty's C example), transmitted
    // with a 2x1 virtual placement and two U+10EEEE placeholder cells.
    fs::write(
        &script,
        r#"#!/bin/sh
printf '\033_Ga=T,f=100,t=d,q=2,U=1,i=3,c=2,r=1;iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==\033\\'
printf '\r\n\033[38;2;0;0;3m'
printf '\364\216\273\256\314\205\314\205\364\216\273\256\314\205\314\215'
printf '\033[39m'
"#,
    )
    .expect("write child script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&script).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).expect("chmod");
    }
    let png_path = dir.path().join("image.png");
    let json_path = dir.path().join("image.json");
    let output = binary()
        .args([
            "--cols",
            "10",
            "--rows",
            "3",
            "--cell-width",
            "20",
            "--cell-height",
            "20",
            "--output",
        ])
        .arg(&png_path)
        .arg("--json")
        .arg(&json_path)
        .arg("--step")
        .arg("sleep:0.2")
        .arg("--assert-image-count")
        .arg("1")
        .arg("--")
        .arg(&script)
        .output()
        .expect("run headless-ghostty");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(&json_path).expect("read JSON")).expect("parse JSON");
    assert_eq!(json["imageCount"], 1);
    assert_eq!(json["placementCount"], 1);
    let placement = &json["images"][0];
    assert_eq!(placement["kind"], "virtual");
    assert_eq!(placement["imageId"], 3);
    assert_eq!(placement["viewportRow"], 1);
    assert_eq!(placement["gridCols"], 2);
    assert_eq!(placement["imageWidth"], 1);
    assert_eq!(placement["imageHeight"], 1);

    let (width, height, pixels) = decode_png(&png_path);
    assert_eq!((width, height), (200, 60));
    let col = placement["viewportCol"].as_i64().expect("col");
    let row = placement["viewportRow"].as_i64().expect("row");
    let offset_x = placement["cellOffsetX"].as_i64().expect("offset x");
    let offset_y = placement["cellOffsetY"].as_i64().expect("offset y");
    let pixel_w = placement["pixelWidth"].as_i64().expect("pixel width");
    let pixel_h = placement["pixelHeight"].as_i64().expect("pixel height");
    let center_x = (col * 20 + offset_x + pixel_w / 2) as usize;
    let center_y = (row * 20 + offset_y + pixel_h / 2) as usize;
    let index = (center_y * width as usize + center_x) * 4;
    assert!(
        pixels[index] > 200 && pixels[index + 1] < 60 && pixels[index + 2] < 60,
        "expected red image pixel at ({center_x}, {center_y}), got {:?}",
        &pixels[index..index + 4]
    );
}

#[test]
fn waits_for_text_and_sends_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = binary()
        .args([
            "--cols",
            "30",
            "--rows",
            "4",
            "--json-stdout",
            "--timeout",
            "5",
            "--step",
            "wait:ready",
            "--step",
            "send:ping\\r",
            "--step",
            "wait:got ping",
            "--assert-text",
            "got ping",
            "--",
            "/bin/sh",
            "-c",
            "printf 'ready\\r\\n'; IFS= read -r line; printf 'got %s\\r\\n' \"$line\"; sleep 5",
        ])
        .output()
        .expect("run headless-ghostty");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("parse stdout JSON");
    let text = json["text"].as_str().expect("text");
    assert!(text.contains("ready"), "{text}");
    assert!(text.contains("got ping"), "{text}");
    let _ = dir;
}

#[test]
fn a_failed_assertion_is_a_nonzero_exit() {
    let output = binary()
        .args([
            "--cols",
            "20",
            "--rows",
            "3",
            "--assert-text",
            "never-present",
            "--",
            "/bin/sh",
            "-c",
            "printf 'hello\\r\\n'",
        ])
        .output()
        .expect("run headless-ghostty");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("assertion failed"), "{stderr}");
}
