//! Skills as folders: finding them, checking them, putting them where an agent looks for them.
use crate::{Res, at, t};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Component, Path, PathBuf},
};

/// Where this collection lives.
pub const HOME: [&str; 4] = ["GUOCHENN/Documents", "GUOCHENN/oil-pencil-portrait", "GUOCHENN/photo-folk-print", "GUOCHENN/photo-shadow-puppet"];
const NOTE: &str = ".photo-skills.json";

#[derive(Clone, Default)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub display: Option<String>,
    /// Paths inside the skill, with `/`.
    pub files: BTreeMap<String, Vec<u8>>,
    pub from: String,
}
#[derive(Deserialize)]
struct Front {
    name: Option<String>,
    description: Option<String>,
}
#[derive(Deserialize, Default)]
struct Interface {
    display_name: Option<String>,
    short_description: Option<String>,
    default_prompt: Option<String>,
}
#[derive(Deserialize, Default)]
struct Agents {
    #[serde(default)]
    interface: Interface,
}
fn front(s: &str) -> Result<Front, String> {
    let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let y = s.strip_prefix("---\n").and_then(|r| r.split_once("\n---")).ok_or_else(|| t("falta el encabezado entre ---", "缺少 --- 之间的头部信息", "the header between --- is missing").to_string())?.0;
    serde_yaml_ng::from_str(y).map_err(|e| e.to_string())
}
impl Skill {
    pub fn text(&self, f: &str) -> Option<&str> {
        std::str::from_utf8(self.files.get(f)?).ok()
    }
    fn new(folder: &str, files: BTreeMap<String, Vec<u8>>, from: &str) -> Skill {
        let mut s = Skill { name: folder.into(), files, from: from.into(), ..Skill::default() };
        if let Some(Ok(f)) = s.text("SKILL.md").map(front) {
            s.name = f.name.filter(|n| kebab(n)).unwrap_or(s.name);
            s.description = f.description.unwrap_or_default();
        }
        s.display = s.text("agents/openai.yaml").and_then(|y| serde_yaml_ng::from_str::<Agents>(y).ok()).and_then(|a| a.interface.display_name);
        s
    }
    /// The skill without its finished samples: what an agent needs to work.
    pub fn sample(path: &str) -> bool {
        ["examples/", "sources/", "assets/examples/", "assets/comparisons/", "references/images/"].iter().any(|d| path.starts_with(d)) && !path.ends_with(".md") && !path.ends_with(".txt")
    }
}
fn kebab(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('-') && !s.ends_with('-') && !s.contains("--") && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// ------------------------------------------------------------------------------------------------ finding

/// Skills in any folder or in a GitHub repository (`owner/name`).
pub fn find(source: &str) -> Res<Vec<Skill>> {
    let p = Path::new(source);
    let (all, name) = if p.exists() {
        let p = p.canonicalize().map_err(at(p))?;
        (read(&p)?, p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()))
    } else if let Some((owner, repo)) = source.trim_start_matches("https://github.com/").trim_end_matches(".git").trim_end_matches('/').split_once('/').filter(|(a, b)| [a, b].iter().all(|x| !x.is_empty() && !x.starts_with('.') && x.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)))) {
        (download(owner, repo)?, repo.to_string())
    } else {
        return Err(format!("{source}: {}", t("no es una carpeta ni un repositorio de GitHub (dueño/nombre)", "既不是文件夹，也不是 GitHub 仓库（用户名/仓库名）", "neither a folder nor a GitHub repository (owner/name)")));
    };
    let roots: Vec<String> = all.keys().filter_map(|k| if k == "SKILL.md" { Some(String::new()) } else { k.strip_suffix("/SKILL.md").map(|d| format!("{d}/")) }).collect();
    let out: Vec<Skill> = roots.iter().map(|r| {
        let files = all.iter().filter(|(k, _)| k.starts_with(r.as_str()) && !roots.iter().any(|o| o.len() > r.len() && o.starts_with(r.as_str()) && k.starts_with(o.as_str()))).map(|(k, v)| (k[r.len()..].to_string(), v.clone())).collect();
        Skill::new(r.trim_end_matches('/').rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(&name), files, source)
    }).collect();
    if out.is_empty() {
        return Err(format!("{source}: {}", t("no hay ningún SKILL.md", "没有找到 SKILL.md", "there is no SKILL.md in it")));
    }
    Ok(out)
}
fn read(root: &Path) -> Res<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(at(&d))? {
            let e = e.map_err(at(&d))?;
            let (p, k, n) = (e.path(), e.file_type().map_err(at(&d))?, e.file_name().to_string_lossy().into_owned());
            if k.is_dir() && ![".git", "node_modules", "target", "__pycache__"].contains(&n.as_str()) {
                todo.push(p);
            } else if k.is_file() && n != NOTE && n != ".DS_Store" {
                let rel = p.strip_prefix(root).unwrap_or(&p).components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                out.insert(rel, std::fs::read(&p).map_err(at(&p))?);
            }
        }
    }
    Ok(out)
}
fn download(owner: &str, repo: &str) -> Res<BTreeMap<String, Vec<u8>>> {
    const MOST: u64 = 600 << 20;
    eprintln!("{} {owner}/{repo} …", t("Descargando", "正在下载", "Downloading"));
    let mut a = ureq::get(format!("https://codeload.github.com/{owner}/{repo}/tar.gz/HEAD")).header("user-agent", "photo-skills").call().map_err(|e| format!("{owner}/{repo}: {e}"))?;
    unpack(a.body_mut().with_config().limit(MOST).reader().take(MOST))
}
/// Only plain files with plain names come out of an archive.
fn unpack(r: impl Read) -> Res<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut total = 0;
    for e in tar::Archive::new(flate2::read::GzDecoder::new(r)).entries().map_err(|e| e.to_string())? {
        let mut e = e.map_err(|e| e.to_string())?;
        if !e.header().entry_type().is_file() {
            continue;
        }
        let p = e.path().map_err(|e| e.to_string())?.into_owned();
        let parts: Option<Vec<String>> = p.components().skip(1).map(|c| if let Component::Normal(x) = c { x.to_str().map(String::from) } else { None }).collect();
        let Some(rel) = parts.filter(|p| !p.is_empty()).map(|p| p.join("/")).filter(|r| safe(r)) else { continue };
        total += e.size();
        if total > 1 << 30 {
            return Err(t("el archivo es demasiado grande", "压缩包过大", "the archive is too large").into());
        }
        let mut v = vec![];
        e.read_to_end(&mut v).map_err(|e| e.to_string())?;
        out.insert(rel, v);
    }
    Ok(out)
}
fn safe(rel: &str) -> bool {
    !rel.is_empty() && rel.split('/').all(|x| !x.is_empty() && x != "." && x != ".." && !x.contains(['\\', ':', '\0']))
}

// ------------------------------------------------------------------------------------------------ checking

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum Level {
    Error,
    Warning,
}
pub struct Finding {
    pub level: Level,
    pub file: String,
    pub text: String,
}
/// Targets of links and pictures in Markdown and HTML, without code blocks.
fn links(s: &str, html: bool) -> Vec<String> {
    let mut out = vec![];
    if !html {
        let mut code = false;
        for l in s.lines() {
            if l.trim_start().starts_with("```") {
                code = !code;
            }
            if code {
                continue;
            }
            // `like this` is text, not a link
            let plain: String = l.split('`').step_by(2).collect::<Vec<_>>().join("` `");
            let mut r = plain.as_str();
            while let Some(i) = r.find("](") {
                r = &r[i + 2..];
                // a path may contain brackets of its own
                let mut deep = 0;
                let end = r.char_indices().find(|(_, c)| match c { '(' => { deep += 1; false } ')' if deep > 0 => { deep -= 1; false } ')' => true, _ => false }).map_or(r.len(), |x| x.0);
                let inner = r[..end].trim();
                let u = inner.strip_prefix('<').and_then(|x| x.split('>').next()).unwrap_or_else(|| inner.split(" \"").next().unwrap_or(""));
                out.push(u.to_string());
                r = &r[end..];
            }
        }
    }
    for a in ["src=\"", "href=\"", "poster=\""] {
        out.extend(s.split(a).skip(1).filter_map(|x| x.split('"').next()).map(String::from));
    }
    out
}
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if let (b'%', Some(x)) = (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            out.push(x);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn join(file: &str, link: &str) -> Option<String> {
    let mut p: Vec<&str> = file.split('/').collect();
    p.pop();
    for x in link.split('/') {
        match x {
            "" | "." => {}
            ".." => { p.pop()?; }
            x => p.push(x),
        }
    }
    Some(p.join("/"))
}
pub fn check(s: &Skill) -> Vec<Finding> {
    let mut out = vec![];
    let mut say = |level, file: &str, text: String| out.push(Finding { level, file: file.into(), text });
    use Level::{Error, Warning};
    match s.text("SKILL.md") {
        None => say(Error, "SKILL.md", t("no es texto UTF-8", "不是 UTF-8 文本", "is not UTF-8 text").into()),
        Some(x) => match front(x) {
            Err(e) => say(Error, "SKILL.md", e),
            Ok(f) => {
                match &f.name {
                    None => say(Error, "SKILL.md", t("falta name", "缺少 name", "name is missing").into()),
                    Some(n) if !kebab(n) => say(Error, "SKILL.md", format!("name: {n:?} {}", t("solo minúsculas, números y guiones", "只能用小写字母、数字和连字符", "only lower-case letters, digits and hyphens"))),
                    Some(_) => {}
                }
                match f.description.as_deref().map(str::trim) {
                    None | Some("") => say(Error, "SKILL.md", t("falta description: sin ella el agente no sabe cuándo usarlo", "缺少 description：没有它，智能体不知道何时使用", "description is missing: without it an agent does not know when to use the skill").into()),
                    Some(d) if d.chars().count() > 1024 => say(Error, "SKILL.md", format!("description: {} > 1024", d.chars().count())),
                    Some(d) if d.contains(['<', '>']) => say(Warning, "SKILL.md", t("description contiene < o >", "description 中含有 < 或 >", "description contains < or >").into()),
                    _ => {}
                }
                if x.lines().count() > 500 {
                    say(Warning, "SKILL.md", t("más de 500 líneas; mové el detalle a references/", "超过 500 行，细节可移到 references/", "more than 500 lines; move the details to references/").into());
                }
            }
        },
    }
    if let Some(y) = s.text("agents/openai.yaml") {
        match serde_yaml_ng::from_str::<Agents>(y) {
            Err(e) => say(Error, "agents/openai.yaml", e.to_string()),
            Ok(a) => {
                if a.interface.default_prompt.as_ref().is_some_and(|p| !p.contains(&format!("${}", s.name))) {
                    say(Error, "agents/openai.yaml", format!("default_prompt: {} ${}", t("no nombra", "没有提到", "does not mention"), s.name));
                }
                if a.interface.short_description.is_none() {
                    say(Warning, "agents/openai.yaml", t("falta short_description", "缺少 short_description", "short_description is missing").into());
                }
            }
        }
    }
    let mut used: BTreeSet<String> = ["SKILL.md", "README.md", "LICENSE", "LICENSE.md", "agents/openai.yaml", "requirements.txt", "comparison.html"].map(String::from).into();
    for (f, b) in &s.files {
        let html = f.ends_with(".html");
        if html || f.ends_with(".md") {
            let Ok(x) = std::str::from_utf8(b) else { say(Error, f, t("no es texto UTF-8", "不是 UTF-8 文本", "is not UTF-8 text").into()); continue };
            for l in links(x, html) {
                let l = l.split(['#', '?']).next().unwrap_or("");
                if l.is_empty() || l.contains("://") || l.starts_with("mailto:") || l.starts_with("data:") {
                    continue;
                }
                match join(f, &unescape(l)) {
                    Some(p) if s.files.contains_key(&p) => { used.insert(p); }
                    Some(p) if s.files.keys().any(|k| k.starts_with(&format!("{p}/"))) => {}
                    _ => say(Error, f, format!("{} {l}", t("enlace roto:", "失效链接：", "broken link:"))),
                }
            }
        }
        let ext = f.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if ["png", "jpg", "jpeg", "webp"].contains(&ext.as_str()) {
            let kind = image::guess_format(b).ok();
            let named = image::ImageFormat::from_extension(&ext);
            if image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).is_none() {
                say(Error, f, t("no se puede leer la imagen", "图片无法读取", "the picture cannot be read").into());
            } else if kind != named {
                say(Warning, f, format!("{} {kind:?}", t("la extensión no corresponde; es", "扩展名不符，实际是", "the extension is wrong; it is")));
            }
            if exif::Reader::new().read_from_container(&mut std::io::Cursor::new(b)).is_ok_and(|e| e.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY).is_some()) {
                say(Warning, f, t("la foto dice dónde se tomó (GPS)", "照片里带有拍摄位置（GPS）", "the photo says where it was taken (GPS)").into());
            }
            if b.len() > 10 << 20 {
                say(Warning, f, format!("{} MB", b.len() >> 20));
            }
        } else if let Some(k) = std::str::from_utf8(b).ok().and_then(secret) {
            say(Error, f, format!("{} ({k}…)", t("parece una clave privada", "疑似密钥", "looks like a secret key")));
        }
    }
    let lone: Vec<&String> = s.files.keys().filter(|f| Skill::sample(f) && !used.contains(*f) && !f.contains("-evidence/")).collect();
    if !lone.is_empty() {
        say(Warning, lone[0], format!("{}{}", t("ningún documento enlaza este archivo", "没有任何文档链接到这个文件", "no document links to this file"), if lone.len() > 1 { format!(" (+{})", lone.len() - 1) } else { String::new() }));
    }
    out.sort_by(|a, b| (a.level, &a.file).cmp(&(b.level, &b.file)));
    out
}
fn secret(s: &str) -> Option<&'static str> {
    [("sk-", 32), ("ghp_", 30), ("github_pat_", 40), ("AKIA", 16), ("AIza", 30), ("xoxb-", 20), ("-----BEGIN PRIVATE", 0), ("-----BEGIN RSA PRIVATE", 0)].into_iter().find(|(p, n)| s.match_indices(p).any(|(i, _)| {
        s[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric()) && s[i + p.len()..].bytes().take_while(|b| b.is_ascii_alphanumeric() || b"-_".contains(b)).count() >= *n
    })).map(|x| x.0)
}

// ------------------------------------------------------------------------------------------------ installing

/// `~/.codex/skills`, `~/.claude/skills`, or any folder.
pub fn place(to: &str) -> Res<PathBuf> {
    let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).ok_or("HOME?");
    Ok(match to {
        "codex" => std::env::var_os("CODEX_HOME").map(PathBuf::from).map_or_else(|| home().map(|h| h.join(".codex")), Ok)?.join("skills"),
        "claude" => home()?.join(".claude/skills"),
        x => x.into(),
    })
}
#[derive(serde::Serialize, Deserialize, Default)]
struct Note {
    from: String,
    files: BTreeMap<String, String>,
}
fn sum(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    New,
    Same,
    Updated,
    /// Files that were changed by hand and therefore left alone.
    Kept(Vec<String>),
}
/// Copies a skill. Whatever its owner changed there stays; `force` moves the changed file aside instead.
pub fn install(s: &Skill, to: &Path, samples: bool, force: bool) -> Res<Done> {
    if !kebab(&s.name) {
        return Err(format!("{}: {:?}", s.from, s.name));
    }
    let dir = to.join(&s.name);
    let was: Option<Note> = std::fs::read(dir.join(NOTE)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let new = !dir.exists();
    let old = was.unwrap_or_default();
    let mut note = Note { from: s.from.clone(), files: BTreeMap::new() };
    let (mut kept, mut wrote) = (vec![], false);
    for (f, b) in s.files.iter().filter(|(f, _)| safe(f) && (samples || !Skill::sample(f) || old.files.contains_key(*f))) {
        let p = dir.join(f);
        let h = sum(b);
        if let Ok(there) = std::fs::read(&p) {
            let there = sum(&there);
            if there == h {
                note.files.insert(f.clone(), h);
                continue;
            }
            if old.files.get(f) != Some(&there) {
                if !force {
                    if let Some(o) = old.files.get(f) {
                        note.files.insert(f.clone(), o.clone());
                    }
                    kept.push(f.clone());
                    continue;
                }
                let aside = (1..).map(|n| dir.join(format!("{f}.{n}.bak"))).find(|p| !p.exists()).unwrap_or_default();
                std::fs::rename(&p, &aside).map_err(at(&p))?;
            }
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(at(d))?;
        }
        std::fs::write(&p, b).map_err(at(&p))?;
        note.files.insert(f.clone(), h);
        wrote = true;
    }
    // a file that left the skill leaves here too, if nobody touched it
    for (f, h) in old.files.iter().filter(|(f, _)| safe(f) && !s.files.contains_key(*f)) {
        let p = dir.join(f);
        if std::fs::read(&p).is_ok_and(|b| sum(&b) == *h) {
            std::fs::remove_file(&p).map_err(at(&p))?;
            wrote = true;
        }
    }
    let j = serde_json::to_vec_pretty(&note).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(NOTE), j).map_err(at(&dir))?;
    Ok(if !kept.is_empty() { Done::Kept(kept) } else if new { Done::New } else if wrote { Done::Updated } else { Done::Same })
}

// ------------------------------------------------------------------------------------------------ prompts and galleries

/// The text to give to an image tool: the skill's own template, or its instructions when it has none.
pub fn prompt(s: &Skill) -> String {
    let by = |w: &str| s.files.keys().filter(|f| f.starts_with("references/") && f.ends_with(".md") && f.contains(w)).find_map(|f| s.text(f));
    let x = by("default-prompt").or_else(|| by("original-prompt")).map_or_else(|| s.text("SKILL.md").unwrap_or("").splitn(3, "---").nth(2).unwrap_or("").to_string(), String::from);
    x.trim().to_string()
}
/// (title, comparison, original, result) of every pair in a skill, from `assets/comparisons` or `sources` + `examples`.
fn pairs(s: &Skill) -> Vec<(String, Vec<String>)> {
    let stem = |f: &str| f.rsplit('/').next().and_then(|n| n.split('.').next()).unwrap_or("").to_string();
    let pic = |f: &&String| [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| f.ends_with(e));
    let of = |d: &str| s.files.keys().filter(|f| f.strip_prefix(d).is_some_and(|r| !r.contains('/'))).filter(pic).cloned().collect::<Vec<_>>();
    let both = of("assets/comparisons/");
    if !both.is_empty() {
        return both.into_iter().map(|f| (stem(&f), vec![f])).collect();
    }
    let (a, b) = (of("sources/"), of("examples/"));
    a.iter().filter_map(|x| Some((stem(x), vec![x.clone(), b.iter().find(|y| stem(y) == stem(x))?.clone()]))).collect()
}
fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// One page with everything that was found, next to small copies of the pictures. Opens from disk, without a server.
pub fn gallery(skills: &[Skill], out: &Path) -> Res<usize> {
    crate::fresh(out)?;
    std::fs::create_dir_all(out.join("img")).map_err(at(out))?;
    let mut n = 0;
    let mut body = String::new();
    let mut nav = String::new();
    for s in skills {
        let title = s.display.as_deref().unwrap_or(&s.name);
        nav += &format!("<a href=\"#{0}\">{1}</a>", s.name, html(title));
        body += &format!("<section id=\"{0}\"><h2>{1}</h2><p class=\"d\">{2}</p><p><code>${0}</code></p><div class=\"g\">", s.name, html(title), html(&s.description));
        for (name, files) in pairs(s) {
            let whole = files.len() == 1;
            body += &format!("<figure class=\"{}\">", if whole { "one" } else { "two" });
            for (k, f) in files.iter().enumerate() {
                let i = photo_of(&s.files[f]).map_err(|e| format!("{}/{f}: {e}", s.name))?;
                let (w, h) = crate::sheet::fit(i.dimensions(), 900.min(i.width()), 2000);
                let file = format!("img/{}-{name}-{k}.jpg", s.name);
                crate::sheet::write(&image::imageops::resize(&i, w, h, image::imageops::FilterType::Lanczos3), &out.join(&file))?;
                let label = if whole { t("original y resultado", "原图与结果", "original and result") } else if k == 0 { t("original", "原图", "original") } else { t("resultado", "结果", "result") };
                body += &format!("<a href=\"{file}\"><img src=\"{file}\" width=\"{w}\" height=\"{h}\" loading=\"lazy\" alt=\"{}: {label}\"></a>", html(&name));
                n += 1;
            }
            body += &format!("<figcaption>{}</figcaption></figure>", html(&name.replace('-', " ")));
        }
        body += "</div></section>";
    }
    let page = format!("<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Photo skills</title><style>{}</style></head><body><header><h1>Photo skills</h1><nav>{nav}</nav></header><main>{body}</main></body></html>", t("es", "zh-CN", "en"),
        ":root{color-scheme:light dark;--b:light-dark(#f3efe6,#1b1a18);--i:light-dark(#262626,#ece7dc);--s:light-dark(#625b52,#a89f92)}*{box-sizing:border-box}body{margin:0;background:var(--b);color:var(--i);font:16px/1.6 system-ui,sans-serif}header,main{max-width:1400px;margin:auto;padding:28px 24px 0}h1{font-size:34px;margin:0 0 14px}h2{font-size:26px;margin:0}nav{display:flex;flex-wrap:wrap;gap:6px 20px}a{color:inherit}section{padding:44px 0 12px;scroll-margin-top:0}.d{max-width:75ch;color:var(--s)}.g{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,360px),1fr));gap:24px;align-items:start}figure{margin:0}.two{display:grid;grid-template-columns:1fr 1fr;gap:6px;grid-column:span 2}img{display:block;width:100%;height:auto;border-radius:4px}figcaption{grid-column:1/-1;color:var(--s);font-size:14px;padding-top:6px}@media(max-width:800px){.two{grid-column:auto}}");
    std::fs::write(out.join("index.html"), page).map_err(at(out))?;
    Ok(n)
}
fn photo_of(b: &[u8]) -> Res<image::RgbImage> {
    image::load_from_memory(b).map(|i| crate::photo::rgb(&i)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn skill(files: &[(&str, &str)]) -> Skill {
        Skill::new("my-skill", files.iter().map(|(a, b)| (a.to_string(), b.as_bytes().to_vec())).collect(), "test")
    }
    const GOOD: &str = "---\nname: my-skill\ndescription: \"Does it: well\"\n---\n# Hi\n[a](references/a%20b.md#x) [w](https://x.y) `[no](code.md)`\n```\n[no](missing.md)\n```\n";
    #[test]
    fn checks() {
        let bad = |f: &[(&str, &str)]| check(&skill(f)).into_iter().map(|x| format!("{:?} {} {}", x.level, x.file, x.text)).collect::<Vec<_>>().join("\n");
        assert!(bad(&[("SKILL.md", GOOD), ("references/a b.md", "x")]).is_empty());
        assert!(bad(&[("SKILL.md", GOOD)]).contains("a%20b.md"));
        assert!(bad(&[("SKILL.md", "---\nname: My Skill\ndescription: a: b\n---\n")]).starts_with("Error SKILL.md"));
        assert!(bad(&[("SKILL.md", "no header")]).contains("---"));
        let two = &[("SKILL.md", "---\nname: my-skill\ndescription: d\n---\n[x](../../etc/passwd)"), ("agents/openai.yaml", "interface:\n  short_description: s\n  default_prompt: use $other"), ("a.png", "not a picture"), ("k.txt", "key sk-abcdefghijklmnopqrstuvwxyz0123456789"), ("n.txt", "the desk-abcdefghijklmnopqrstuvwxyz0123456789")];
        let b = bad(two);
        assert!(b.contains("passwd") && b.contains("$my-skill") && b.contains("a.png") && b.contains("k.txt") && !b.contains("n.txt"), "{b}");
    }
    #[test]
    fn installing_respects_changes() {
        let d = std::env::temp_dir().join(format!("photo-skills-i-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut s = skill(&[("SKILL.md", GOOD), ("references/a b.md", "one"), ("examples/x.png", "big"), ("old.md", "old")]);
        let read = |f: &str| std::fs::read_to_string(d.join("my-skill").join(f)).ok();
        assert_eq!(install(&s, &d, false, false).unwrap(), Done::New);
        assert_eq!(read("examples/x.png"), None);
        assert_eq!(install(&s, &d, false, false).unwrap(), Done::Same);
        s.files.insert("references/a b.md".into(), b"two".to_vec());
        s.files.remove("old.md");
        assert_eq!(install(&s, &d, false, false).unwrap(), Done::Updated);
        assert_eq!((read("references/a b.md").as_deref(), read("old.md")), (Some("two"), None));
        std::fs::write(d.join("my-skill/references/a b.md"), "mine").unwrap();
        s.files.insert("references/a b.md".into(), b"three".to_vec());
        for _ in 0..2 {
            assert_eq!(install(&s, &d, true, false).unwrap(), Done::Kept(vec!["references/a b.md".into()]));
            assert_eq!(read("references/a b.md").as_deref(), Some("mine"));
        }
        assert_eq!(install(&s, &d, true, true).unwrap(), Done::Updated);
        assert_eq!((read("references/a b.md").as_deref(), read("references/a b.md.1.bak").as_deref()), (Some("three"), Some("mine")));
        // a folder that was put there by hand
        std::fs::remove_file(d.join("my-skill").join(NOTE)).unwrap();
        std::fs::write(d.join("my-skill/SKILL.md"), "mine").unwrap();
        assert_eq!(install(&s, &d, true, false).unwrap(), Done::Kept(vec!["SKILL.md".into()]));
        s.name = "../evil".into();
        assert!(install(&s, &d, true, true).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn archives_cannot_write_elsewhere() {
        let mut b = tar::Builder::new(vec![]);
        for p in ["repo/SKILL.md", "repo/a/b.md"] {
            let mut h = tar::Header::new_gnu();
            h.set_size(2);
            h.set_cksum();
            b.append_data(&mut h, p, &b"ok"[..]).unwrap();
        }
        // the builder refuses such names, so the header is written by hand
        let mut h = tar::Header::new_gnu();
        h.as_gnu_mut().unwrap().name[..15].copy_from_slice(b"repo/../../evil");
        h.set_size(2);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        b.append(&h, &b"no"[..]).unwrap();
        let raw = b.into_inner().unwrap();
        let mut z = flate2::read::GzEncoder::new(&raw[..], flate2::Compression::fast());
        let mut gz = vec![];
        z.read_to_end(&mut gz).unwrap();
        assert_eq!(unpack(&gz[..]).unwrap().into_keys().collect::<Vec<_>>(), ["SKILL.md", "a/b.md"]);
        assert!(!safe("a/../b") && !safe("C:/x") && !safe("a\\b") && safe("a/b c.md"));
    }
}
