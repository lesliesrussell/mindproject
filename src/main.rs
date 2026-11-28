//! mind — keyboard-driven mind maps and diagrams.
//!
//! Usage: `mind [path/to/map.mind ...]`

// A Windows release build is a GUI app: no console window behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ai;
mod app;
mod doc;
mod export;
mod keys;
mod layout;
mod md;
mod motion;
mod outline;
mod search;
mod shape;
mod theme;
mod view;

use gpui::{actions, Application, KeyBinding, Menu, MenuItem};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

actions!(mind, [Quit, NewWindow, OpenExample]);

/// `file:///Users/me/My%20Map.mind` → `/Users/me/My Map.mind`;
/// `file:///C:/Users/me/a.mind` → `C:/Users/me/a.mind`.
fn path_from_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    // A Windows drive: the slash before `C:` is part of the URL, not the path.
    let b = rest.as_bytes();
    let rest = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' { &rest[1..] } else { rest };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

/// Open `path`, reusing the window if it is a fresh untitled map nobody has
/// typed in (what Finder launches give us before the file arrives).
fn open_path(cx: &mut gpui::App, path: PathBuf) {
    let windows = cx.windows();
    if windows.len() == 1 {
        if let Some(w) = windows[0].downcast::<view::MindView>() {
            let mut reused = false;
            let _ = w.update(cx, |v, window, cx| {
                if v.app.is_blank() && v.app.mode != app::Mode::Palette {
                    v.app.open_initial(&path);
                    reused = true;
                    window.activate_window();
                    cx.notify();
                }
            });
            if reused {
                return;
            }
        }
    }
    view::open_map_window(cx, Some(path), false);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("-psn_")).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "mind — keyboard-driven mind maps and diagrams\n\nUsage: mind [FILE.mind ...]\n\n\
             Each file opens in its own window. With no file, starts an untitled mind map.\n\
             Press ? in the app for every key."
        );
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("mind {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    // Files opened from Finder (double-click, drag onto the Dock icon) arrive
    // as URLs, outside any app context; queue them for the app loop.
    let incoming: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(vec![]));
    let app = Application::new();
    {
        let q = incoming.clone();
        app.on_open_urls(move |urls| q.borrow_mut().extend(urls.iter().filter_map(|u| path_from_url(u))));
    }
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            view::open_map_window(cx, None, false);
        }
    });

    app::load_settings(app::default_config_dir().as_deref());
    app.run(move |cx| {
        view::load_fonts(cx);

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &NewWindow, cx| view::open_map_window(cx, None, true));
        cx.on_action(|_: &OpenExample, cx| {
            view::open_map_window(cx, None, false);
            if let Some(w) = cx.windows().last().and_then(|w| w.downcast::<view::MindView>()) {
                let _ = w.update(cx, |v, _, cx| {
                    v.app.apply(keys::Action::OpenPalette(keys::PaletteKind::Examples));
                    cx.notify();
                });
            }
        });
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus(vec![
            Menu { name: "mind".into(), items: vec![MenuItem::action("Quit mind", Quit)] },
            Menu { name: "File".into(), items: vec![MenuItem::action("New Window", NewWindow), MenuItem::action("Open Example…", OpenExample)] },
        ]);

        if args.is_empty() {
            view::open_map_window(cx, None, false);
        }
        for a in &args {
            view::open_map_window(cx, Some(app::expand_path(a)), false);
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let q = incoming.clone();
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let paths: Vec<PathBuf> = q.borrow_mut().drain(..).collect();
            if paths.is_empty() {
                continue;
            }
            if cx
                .update(|cx| {
                    for p in paths {
                        open_path(cx, p);
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls() {
        assert_eq!(path_from_url("file:///Users/me/My%20Map.mind"), Some(PathBuf::from("/Users/me/My Map.mind")));
        assert_eq!(path_from_url("file://localhost/tmp/a.mind"), Some(PathBuf::from("/tmp/a.mind")));
        assert_eq!(path_from_url("file:///tmp/caf%C3%A9.mind"), Some(PathBuf::from("/tmp/café.mind")));
        assert_eq!(path_from_url("https://example.com"), None);
        assert_eq!(path_from_url("file:///C:/Users/me/My%20Map.mind"), Some(PathBuf::from("C:/Users/me/My Map.mind")));
    }
}
