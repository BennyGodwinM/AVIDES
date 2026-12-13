//! Native macOS menu bar. The menu model and the id -> action mapping are plain data so they are
//! tested on every platform; only `Menu::install` (macOS) touches the `muda` crate.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

/// What the egui app does when a menu item is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CheckForUpdates,
    Open,
    Save,
    SaveAs,
    ExportReport,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    ToggleSidebar,
    ToggleTheme,
    /// Zero-based index into the tab strip.
    Tab(usize),
    OpenGuide,
}

/// Items the operating system implements itself (no round trip through egui).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Native {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Minimize,
    Zoom,
    Fullscreen,
    CloseWindow,
}

#[derive(Clone)]
pub enum Entry {
    Item {
        id: String,
        label: String,
        /// muda accelerator string, `CmdOrCtrl+Shift+S` style.
        accel: Option<&'static str>,
        action: Action,
    },
    Native(Native),
    Separator,
}

pub struct Submenu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

const TAB_KEYS: [&str; 10] = [
    "CmdOrCtrl+1",
    "CmdOrCtrl+2",
    "CmdOrCtrl+3",
    "CmdOrCtrl+4",
    "CmdOrCtrl+5",
    "CmdOrCtrl+6",
    "CmdOrCtrl+7",
    "CmdOrCtrl+8",
    "CmdOrCtrl+9",
    "CmdOrCtrl+0",
];

fn id_of(a: Action) -> String {
    match a {
        Action::Tab(i) => format!("tab.{i}"),
        other => format!("{other:?}"),
    }
}

fn item(label: &str, accel: Option<&'static str>, action: Action) -> Entry {
    Entry::Item {
        id: id_of(action),
        label: label.into(),
        accel,
        action,
    }
}

/// The whole menu bar. `tabs` are the tab names in strip order.
pub fn model(tabs: &[&str]) -> Vec<Submenu> {
    use Action::*;
    let tab_items = tabs
        .iter()
        .take(TAB_KEYS.len())
        .enumerate()
        .map(|(i, n)| item(n, Some(TAB_KEYS[i]), Tab(i)))
        .collect();
    vec![
        Submenu {
            title: "Aircraft Constraint Designer",
            entries: vec![
                Entry::Native(Native::About),
                item("Check for Updates…", None, CheckForUpdates),
                Entry::Separator,
                Entry::Native(Native::Services),
                Entry::Separator,
                Entry::Native(Native::Hide),
                Entry::Native(Native::HideOthers),
                Entry::Native(Native::ShowAll),
                Entry::Separator,
                Entry::Native(Native::Quit),
            ],
        },
        Submenu {
            title: "File",
            entries: vec![
                item("Open…", Some("CmdOrCtrl+O"), Open),
                Entry::Separator,
                item("Save", Some("CmdOrCtrl+S"), Save),
                item("Save As…", Some("CmdOrCtrl+Shift+S"), SaveAs),
                Entry::Separator,
                item("Export Report…", Some("CmdOrCtrl+E"), ExportReport),
                Entry::Separator,
                Entry::Native(Native::CloseWindow),
            ],
        },
        // No accelerators here: the text fields inside egui own Cmd+Z/C/V/X/A, and a native
        // key equivalent would swallow them before egui sees them.
        Submenu {
            title: "Edit",
            entries: vec![
                item("Undo", None, Undo),
                item("Redo", None, Redo),
                Entry::Separator,
                item("Cut", None, Cut),
                item("Copy", None, Copy),
                item("Paste", None, Paste),
                item("Select All", None, SelectAll),
            ],
        },
        Submenu {
            title: "View",
            entries: [
                vec![
                    item("Toggle Sidebar", Some("CmdOrCtrl+B"), ToggleSidebar),
                    item("Dark / Light Theme", Some("CmdOrCtrl+Shift+L"), ToggleTheme),
                    Entry::Separator,
                ],
                tab_items,
                vec![Entry::Separator, Entry::Native(Native::Fullscreen)],
            ]
            .concat(),
        },
        Submenu {
            title: "Window",
            entries: vec![Entry::Native(Native::Minimize), Entry::Native(Native::Zoom)],
        },
        Submenu {
            title: "Help",
            entries: vec![item(
                "Aircraft Constraint Designer Guide",
                Some("CmdOrCtrl+Shift+/"),
                OpenGuide,
            )],
        },
    ]
}

/// Map a menu item id back to its action.
pub fn action_for_id(id: &str, tabs: usize) -> Option<Action> {
    model(&vec![""; tabs])
        .iter()
        .flat_map(|m| &m.entries)
        .find_map(|e| match e {
            Entry::Item { id: i, action, .. } if i == id => Some(*action),
            _ => None,
        })
}

#[cfg(target_os = "macos")]
pub use imp::Menu;

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use muda::{accelerator::Accelerator, AboutMetadata, MenuEvent, MenuItem, PredefinedMenuItem};
    use std::sync::mpsc::{channel, Receiver};

    /// Keeps the menu alive and delivers chosen actions.
    pub struct Menu {
        _menu: muda::Menu,
        rx: Receiver<String>,
        tabs: usize,
    }

    impl Menu {
        /// Build the menu bar and attach it to NSApp. Call once from the main thread after the event loop started.
        pub fn install(tabs: &[&str], ctx: &eframe::egui::Context) -> Option<Menu> {
            let menu = muda::Menu::new();
            for sub in model(tabs) {
                let s = muda::Submenu::new(sub.title, true);
                for e in &sub.entries {
                    let _ = match e {
                        Entry::Separator => s.append(&PredefinedMenuItem::separator()),
                        Entry::Item {
                            id, label, accel, ..
                        } => {
                            let acc = accel.and_then(|a| a.parse::<Accelerator>().ok());
                            s.append(&MenuItem::with_id(id.as_str(), label, true, acc))
                        }
                        Entry::Native(n) => s.append(&match n {
                            Native::About => PredefinedMenuItem::about(
                                None,
                                Some(AboutMetadata {
                                    name: Some("Aircraft Constraint Designer".into()),
                                    version: Some(env!("CARGO_PKG_VERSION").into()),
                                    ..Default::default()
                                }),
                            ),
                            Native::Services => PredefinedMenuItem::services(None),
                            Native::Hide => PredefinedMenuItem::hide(None),
                            Native::HideOthers => PredefinedMenuItem::hide_others(None),
                            Native::ShowAll => PredefinedMenuItem::show_all(None),
                            Native::Quit => PredefinedMenuItem::quit(None),
                            Native::Minimize => PredefinedMenuItem::minimize(None),
                            Native::Zoom => PredefinedMenuItem::maximize(Some("Zoom")),
                            Native::Fullscreen => PredefinedMenuItem::fullscreen(None),
                            Native::CloseWindow => PredefinedMenuItem::close_window(None),
                        }),
                    };
                }
                let _ = menu.append(&s);
                match sub.title {
                    "Window" => s.set_as_windows_menu_for_nsapp(),
                    "Help" => s.set_as_help_menu_for_nsapp(),
                    _ => {}
                }
            }
            menu.init_for_nsapp();
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                let _ = tx.send(e.id.0);
                ctx.request_repaint();
            }));
            Some(Menu {
                _menu: menu,
                rx,
                tabs: tabs.len(),
            })
        }

        /// Actions chosen since the last call.
        pub fn poll(&self) -> Vec<Action> {
            self.rx
                .try_iter()
                .filter_map(|id| action_for_id(&id, self.tabs))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: [&str; 10] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];

    fn items() -> Vec<(String, Option<&'static str>, Action)> {
        model(&TABS)
            .iter()
            .flat_map(|m| &m.entries)
            .filter_map(|e| match e {
                Entry::Item {
                    id, accel, action, ..
                } => Some((id.clone(), *accel, *action)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn ids_unique_and_roundtrip() {
        let it = items();
        let mut ids: Vec<_> = it.iter().map(|i| i.0.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), it.len());
        for (id, _, a) in it {
            assert_eq!(action_for_id(&id, 10), Some(a));
        }
        assert_eq!(action_for_id("nope", 10), None);
    }

    #[test]
    fn tabs_use_cmd_digits_in_order() {
        let tabs: Vec<_> = items()
            .into_iter()
            .filter(|i| matches!(i.2, Action::Tab(_)))
            .collect();
        assert_eq!(tabs.len(), 10);
        for (i, t) in tabs.iter().enumerate() {
            assert_eq!(t.2, Action::Tab(i));
            assert_eq!(
                t.1,
                Some(
                    [
                        "CmdOrCtrl+1",
                        "CmdOrCtrl+2",
                        "CmdOrCtrl+3",
                        "CmdOrCtrl+4",
                        "CmdOrCtrl+5",
                        "CmdOrCtrl+6",
                        "CmdOrCtrl+7",
                        "CmdOrCtrl+8",
                        "CmdOrCtrl+9",
                        "CmdOrCtrl+0"
                    ][i]
                )
            );
        }
    }

    #[test]
    fn required_menus_and_actions_present() {
        let m = model(&TABS);
        let titles: Vec<_> = m.iter().map(|s| s.title).collect();
        assert_eq!(titles[1..], ["File", "Edit", "View", "Window", "Help"]);
        let acts: Vec<_> = items().into_iter().map(|i| i.2).collect();
        for a in [
            Action::Open,
            Action::Save,
            Action::SaveAs,
            Action::ExportReport,
            Action::CheckForUpdates,
            Action::Undo,
            Action::Redo,
            Action::Cut,
            Action::Copy,
            Action::Paste,
            Action::SelectAll,
            Action::ToggleSidebar,
            Action::ToggleTheme,
            Action::OpenGuide,
        ] {
            assert!(acts.contains(&a), "{a:?}");
        }
    }

    #[test]
    fn edit_items_have_no_native_accelerators() {
        for (_, acc, a) in items() {
            if matches!(
                a,
                Action::Undo
                    | Action::Redo
                    | Action::Cut
                    | Action::Copy
                    | Action::Paste
                    | Action::SelectAll
            ) {
                assert!(acc.is_none());
            }
        }
    }
}
