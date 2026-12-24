#![allow(clippy::print_stdout)]
use clap::{Parser, Subcommand};
use photoskills::{Lang, Res, draw, photo, set_lang, sheet, skill::{self, Done, Level, Skill}, t};
use std::{path::PathBuf, process::ExitCode};

/// Photo skills for AI agents: install, check, compare, and simulated drawing videos.
///
/// Skills de foto para agentes: instalar, revisar, comparar y vídeos de dibujo simulado.
/// 给 AI 智能体用的照片技能：安装、检查、做对比图和模拟绘画视频。
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Language [default: that of the system]
    #[arg(long, global = true, value_enum)]
    lang: Option<Lang>,
    #[command(subcommand)]
    run: Run,
}
#[derive(Subcommand)]
enum Run {
    /// List skills / Listar / 列出技能
    List { sources: Vec<String> },
    /// Find broken links, wrong headers, forgotten keys and places / Revisar / 检查
    Check { sources: Vec<String> },
    /// Copy skills to where an agent looks for them / Instalar / 安装
    Install {
        /// Folders or GitHub repositories (owner/name) [default: this collection]
        sources: Vec<String>,
        /// codex, claude or a folder
        #[arg(long, default_value = "codex")]
        to: String,
        /// Only this skill; may be repeated
        #[arg(long)]
        only: Vec<String>,
        /// Also the finished sample pictures
        #[arg(long)]
        samples: bool,
        /// Replace files that were changed by hand (they are kept as .bak)
        #[arg(long)]
        force: bool,
    },
    /// Size, colours and light of a photo / Mirar una foto / 分析照片
    Look { photos: Vec<PathBuf> },
    /// The prompt of a skill, with the facts of a photo / Prompt / 提示词
    Prompt {
        skill: String,
        photo: Option<PathBuf>,
        /// Where the skill is [default: this collection]
        #[arg(long)]
        from: Vec<String>,
    },
    /// Original and result on one sheet, both complete / Comparación / 对比图
    Compare {
        original: PathBuf,
        #[arg(required = true)]
        results: Vec<PathBuf>,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long, default_value = "")]
        title: String,
        /// Next to each other instead of above
        #[arg(long)]
        beside: bool,
    },
    /// Two exact halves: the photo above, pixel for pixel, the print below / Cartel / 上下各半的海报
    Poster {
        photo: PathBuf,
        print: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
        /// Width : height
        #[arg(long, default_value = "3:4")]
        ratio: String,
        /// Width in pixels [default: keeps every pixel of the photo]
        #[arg(long)]
        width: Option<u32>,
        /// Colour beside the photo, #RRGGBB
        #[arg(long)]
        edge: Option<String>,
    },
    /// One page with all skills and their samples / Galería / 图库网页
    Gallery {
        sources: Vec<String>,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Simulated drawing process as a video / Vídeo de dibujo simulado / 模拟绘画视频
    Draw(draw::Options),
}
fn system() -> Lang {
    let env = ["LC_ALL", "LANG"].iter().find_map(|k| std::env::var(k).ok()).filter(|v| v.len() > 1 && !v.starts_with("C."));
    let l = env.or_else(|| {
        // Windows has no LANG
        let o = std::process::Command::new("reg").args(["query", r"HKCU\Control Panel\International", "/v", "LocaleName"]).output().ok()?;
        String::from_utf8_lossy(&o.stdout).split_whitespace().last().map(String::from)
    }).unwrap_or_default().to_lowercase();
    if l.starts_with("es") { Lang::Es } else if l.starts_with("zh") { Lang::Zh } else { Lang::En }
}
fn all(sources: &[String]) -> Res<Vec<Skill>> {
    let own: Vec<String> = skill::HOME.map(String::from).to_vec();
    let mut out = vec![];
    for s in if sources.is_empty() { &own } else { sources } {
        out.extend(skill::find(s)?);
    }
    Ok(out)
}
fn run(c: Run) -> Res<bool> {
    match c {
        Run::List { sources } => {
            for s in all(&sources)? {
                println!("{}{}\n    {}", s.name, s.display.map_or(String::new(), |d| format!("  ·  {d}")), s.description);
            }
        }
        Run::Check { sources } => {
            let mut good = true;
            for s in all(&sources)? {
                let l = skill::check(&s);
                let bad = l.iter().filter(|f| f.level == Level::Error).count();
                good &= bad == 0;
                println!("{} {}  ({} {})", if bad > 0 { "✗" } else { "✓" }, s.name, s.files.len(), t("archivos", "个文件", "files"));
                for f in l {
                    println!("    {} {}: {}", if f.level == Level::Error { t("error", "错误", "error") } else { t("aviso", "提醒", "note") }, f.file, f.text);
                }
            }
            return Ok(good);
        }
        Run::Install { sources, to, only, samples, force } => {
            let to = skill::place(&to)?;
            let l = all(&sources)?;
            if let Some(o) = only.iter().find(|o| l.iter().all(|s| s.name != **o)) {
                return Err(format!("{o}: {}", t("no existe", "没有这个技能", "there is no such skill")));
            }
            for s in l.iter().filter(|s| only.is_empty() || only.contains(&s.name)) {
                let d = skill::install(s, &to, samples, force)?;
                println!("{}: {}", to.join(&s.name).display(), match &d {
                    Done::New => t("instalado", "已安装", "installed"),
                    Done::Same => t("ya estaba al día", "已是最新", "already up to date"),
                    Done::Updated => t("actualizado", "已更新", "updated"),
                    Done::Kept(_) => t("se conservaron tus cambios en:", "保留了你改过的文件：", "your own changes were kept in:"),
                });
                if let Done::Kept(l) = d {
                    l.iter().for_each(|f| println!("    {f}"));
                    println!("    {}", t("(--force los reemplaza y guarda los tuyos como .bak)", "（--force 会替换它们，并把你的版本存为 .bak）", "(--force replaces them and keeps yours as .bak)"));
                }
            }
        }
        Run::Look { photos } => {
            for p in photos {
                let l = photo::look(&p)?;
                println!("{}\n{}- {}: {}", p.display(), l.facts(), t("Paleta", "配色", "Palette"), l.palette.iter().map(|c| format!("{} {:.0}%", c.hex, c.share * 100.0)).collect::<Vec<_>>().join("  "));
                if l.sharp < 40.0 { println!("! {}", t("se ve poco nítida", "画面偏软，可能不够清晰", "it looks soft")); }
                if l.size.0.min(l.size.1) < 700 { println!("! {}", t("es pequeña para un cartel", "尺寸偏小，不适合做海报", "it is small for a poster")); }
                if l.located { println!("! {}", t("guarda el lugar donde se tomó (GPS); quitalo antes de publicarla", "照片里带有拍摄位置（GPS），公开前请去掉", "it says where it was taken (GPS); remove that before publishing")); }
            }
        }
        Run::Prompt { skill, photo, from } => {
            let l = all(&from)?;
            let s = l.iter().find(|s| s.name == skill).ok_or_else(|| format!("{skill}: {}\n{}", t("no existe; hay:", "没有这个技能，现有：", "there is no such skill; there are:"), l.iter().map(|s| format!("    {}", s.name)).collect::<Vec<_>>().join("\n")))?;
            println!("{}", skill::prompt(s));
            if let Some(p) = photo {
                println!("\n## {}\n\n{}", t("Datos medidos de esta foto", "本次照片的实测信息", "Measured facts of this photo"), photo::look(&p)?.facts());
            }
        }
        Run::Compare { original, results, out, title, beside } => {
            let r = results.iter().map(|p| sheet::load(p)).collect::<Res<Vec<_>>>()?;
            let w = sheet::Words { title: &title, before: t("ORIGINAL", "原图", "ORIGINAL"), after: t("RESULTADO", "结果", "RESULT") };
            sheet::save(&sheet::compare(&sheet::load(&original)?, &r, &w, beside)?, &out)?;
            println!("{}", out.display());
        }
        Run::Poster { photo, print, out, ratio, width, edge } => {
            let r = ratio.split_once(':').and_then(|(a, b)| Some((a.parse().ok().filter(|x| *x > 0)?, b.parse().ok().filter(|x| *x > 0)?))).ok_or_else(|| format!("--ratio {ratio}: 3:4"))?;
            let e = edge.map(|e| { let h = e.trim_start_matches('#'); u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6).map(|v| image::Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8])).ok_or_else(|| format!("--edge {e}: #RRGGBB")) }).transpose()?;
            let (a, b) = (sheet::load(&photo)?, sheet::load(&print)?);
            let (p, (_, _, w, h)) = sheet::poster(&a, &b, r, width, e)?;
            sheet::save(&p, &out)?;
            println!("{}  {}×{}", out.display(), p.width(), p.height());
            let png = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("webp"));
            println!("{}", if (w, h) != a.dimensions() { t("La foto se redujo o amplió para ese ancho.", "照片按指定宽度缩放过。", "The photo was scaled to that width.") } else if png { t("La foto conserva todos sus píxeles.", "照片像素完全保留。", "The photo keeps every pixel.") } else { t("La foto conserva su tamaño; para píxeles idénticos usá .png.", "照片尺寸不变；要逐像素一致请输出 .png。", "The photo keeps its size; use .png for identical pixels.") });
        }
        Run::Gallery { sources, out } => {
            let n = skill::gallery(&all(&sources)?, &out)?;
            println!("{}  ({n})", out.join("index.html").display());
        }
        Run::Draw(o) => {
            let info = draw::render(&o, |n, of| eprint!("\r{:3}%", n * 100 / of))?;
            eprintln!();
            println!("{}", serde_json::to_string_pretty(&info).unwrap_or_default());
        }
    }
    Ok(true)
}
fn main() -> ExitCode {
    let c = Cli::parse();
    set_lang(c.lang.unwrap_or_else(system));
    match run(c.run) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("photo-skills: {e}");
            ExitCode::from(2)
        }
    }
}
