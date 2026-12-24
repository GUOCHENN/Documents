//! What the command line program is made of.
pub mod draw;
pub mod photo;
pub mod sheet;
pub mod skill;

use std::sync::OnceLock;

pub type Res<T> = Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, clap::ValueEnum)]
pub enum Lang {
    Es,
    Zh,
    En,
}
static LANG: OnceLock<Lang> = OnceLock::new();
pub fn set_lang(l: Lang) {
    let _ = LANG.set(l);
}
/// Everything the program says, in the three languages of these skills.
pub fn t(es: &'static str, zh: &'static str, en: &'static str) -> &'static str {
    match LANG.get().copied().unwrap_or(Lang::En) {
        Lang::Es => es,
        Lang::Zh => zh,
        Lang::En => en,
    }
}
pub fn at(path: &std::path::Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}
/// Never writes over something that is already there.
pub fn fresh(path: &std::path::Path) -> Res<()> {
    if path.exists() {
        return Err(format!("{}: {}", path.display(), t("ya existe; elegí otro nombre", "文件已存在，请换一个名字", "already exists; choose another name")));
    }
    match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => std::fs::create_dir_all(p).map_err(at(p)),
        None => Ok(()),
    }
}
