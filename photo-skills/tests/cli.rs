//! The program as people use it.
#![allow(clippy::unwrap_used)]
use image::{Rgb, RgbImage};
use std::{path::{Path, PathBuf}, process::{Command, Output}};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("photo-skills-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn run(d: &Path, a: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_photo-skills")).current_dir(d).args(["--lang", "en"]).args(a).output().unwrap()
}
fn ok(d: &Path, a: &[&str]) -> String {
    let o = run(d, a);
    assert!(o.status.success(), "{a:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}
fn write(p: PathBuf, b: impl AsRef<[u8]>) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}
fn ball(d: &Path) {
    RgbImage::from_fn(300, 400, |x, y| Rgb(if (f64::from(x) - 150.0).hypot(f64::from(y) - 210.0) < 80.0 { [190, 50, 40] } else { [236, 230, 220] })).save(d.join("ball.png")).unwrap();
}
fn repo(d: &Path) {
    ball(d);
    let s = d.join("repo/skills/my-print");
    write(s.join("SKILL.md"), "---\nname: my-print\ndescription: Turns a photo into a print\n---\n[p](references/default-prompt.md)\n");
    write(s.join("references/default-prompt.md"), "Print it.\n");
    write(s.join("agents/openai.yaml"), "interface:\n  display_name: \"My <print>\"\n  short_description: s\n  default_prompt: Use $my-print\n");
    for f in ["sources/01-ball.png", "examples/01-ball.png"] {
        write(s.join(f), std::fs::read(d.join("ball.png")).unwrap());
    }
}
#[test]
fn a_skill_from_the_folder_to_the_agent() {
    let d = dir("skill");
    repo(&d);
    assert!(ok(&d, &["list", "repo"]).contains("my-print  ·  My <print>"));
    assert!(ok(&d, &["check", "repo"]).contains("✓ my-print"));
    assert!(ok(&d, &["install", "repo", "--to", "agent"]).contains("installed"));
    assert!(d.join("agent/my-print/references/default-prompt.md").exists() && !d.join("agent/my-print/examples").exists());
    assert!(ok(&d, &["install", "repo", "--to", "agent"]).contains("up to date"));
    let p = ok(&d, &["prompt", "my-print", "ball.png", "--from", "repo"]);
    assert!(p.starts_with("Print it.") && p.contains("300×400") && p.contains("#BE3228"), "{p}");
    ok(&d, &["gallery", "repo", "-o", "site"]);
    let h = std::fs::read_to_string(d.join("site/index.html")).unwrap();
    assert!(h.contains("My &lt;print&gt;") && d.join("site/img/my-print-01-ball-1.jpg").exists());
    write(d.join("repo/skills/my-print/README.md"), "[gone](nothing.md)");
    let o = run(&d, &["check", "repo"]);
    assert!(o.status.code() == Some(1) && String::from_utf8_lossy(&o.stdout).contains("nothing.md"));
    assert_eq!(run(&d, &["install", "repo", "--only", "other", "--to", "agent"]).status.code(), Some(2));
    assert_eq!(run(&d, &["list", "no/such/place"]).status.code(), Some(2));
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn sheets_do_not_overwrite() {
    let d = dir("sheet");
    ball(&d);
    ok(&d, &["compare", "ball.png", "ball.png", "-o", "out/c.jpg", "--title", "01 · Ball"]);
    assert_eq!(run(&d, &["compare", "ball.png", "ball.png", "-o", "out/c.jpg"]).status.code(), Some(2));
    assert!(ok(&d, &["poster", "ball.png", "ball.png", "-o", "p.png"]).contains("keeps every pixel"));
    assert_eq!(image::image_dimensions(d.join("p.png")).unwrap(), (600, 800));
    for bad in [&["poster", "ball.png", "ball.png", "-o", "q.png", "--ratio", "0:4"][..], &["poster", "ball.png", "ball.png", "-o", "q.png", "--edge", "red"], &["compare", "no.png", "ball.png", "-o", "q.png"]] {
        assert_eq!(run(&d, bad).status.code(), Some(2));
    }
    std::fs::remove_dir_all(d).unwrap();
}
/// Needs ffmpeg: cargo test -- --include-ignored
#[test]
#[ignore = "needs ffmpeg"]
fn a_small_film() {
    let d = dir("film");
    ball(&d);
    let small = ["--long-edge", "320", "--fps", "12", "--duration", "2"];
    let j = ok(&d, &[&["draw", "ball.png", "-o", "f/ball.mp4", "--preview"][..], &small].concat());
    assert!(j.contains("\"simulation\": true") && j.contains("\"nb_frames\": \"24\"") && j.contains("\"width\": 240"));
    for f in ["ball.mp4", "ball.json", "ball-preview.mp4", "ball-comparison.jpg", "ball-evidence/foreground-mask.png", "ball-evidence/03-subject.jpg"] {
        assert!(d.join("f").join(f).exists(), "{f}");
    }
    assert!(!d.join("f/ball.part.mp4").exists());
    // not over an existing file, not with a mask of another shape
    assert_eq!(run(&d, &[&["draw", "ball.png", "-o", "f/ball.mp4"][..], &small].concat()).status.code(), Some(2));
    RgbImage::new(400, 100).save(d.join("m.png")).unwrap();
    assert_eq!(run(&d, &[&["draw", "ball.png", "-o", "g.mp4", "--mask", "m.png"][..], &small].concat()).status.code(), Some(2));
    ok(&d, &["draw", "ball.png", "-o", "h/x.mp4", "--mask-only"]);
    assert!(d.join("h/x-evidence/mask-check.jpg").exists() && !d.join("h/x.mp4").exists());
    std::fs::remove_dir_all(d).unwrap();
}
