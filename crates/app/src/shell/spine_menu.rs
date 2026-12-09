//! The spine's commands: a tab's menu, on a right click, and the "+" tab that lists one more notebook.
use super::frame::Frame;
use super::tabs::{self, Key};
use gpui::{
    AppContext, Context, Entity, PathPromptOptions, Pixels, Point, SharedString, Subscription,
    Window,
};
use note_page::style;
use std::path::PathBuf;
use ui_kit::menu::{Commands, MenuEvent};

/// The commands of a tab.
const ITEMS: [&str; 3] = ["Open page", "Show in file manager", "Remove from notebooks"];

/// A tab's menu, open, and the tab it is for with its folder.
pub(super) struct TabMenu {
    pub menu: Entity<Commands>,
    tab: Key,
    folder: Option<PathBuf>,
    _events: Subscription,
}

impl Frame {
    /// Show the commands of `tab`, at `at`.
    pub(super) fn tab_menu(
        &mut self,
        tab: Key,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spine = tabs::spine(cx);
        let folder = tabs::find(&tab, &spine).reach(&spine).map(|r| r.folder);
        let removable = tab.root().is_some();
        let items = ITEMS.iter().enumerate().take(if removable { 3 } else { 2 });
        let items = items
            .map(|(n, l)| (SharedString::from(*l), n != 1 || folder.is_some()))
            .collect();
        let p = style::palette();
        let menu = cx.new(|cx| Commands::new("Tab", items, at, p, window, cx));
        let _events = cx.subscribe_in(&menu, window, |f, _, e: &MenuEvent, w, cx| {
            f.on_tab_menu(e, w, cx)
        });
        self.tab_menu = Some(TabMenu {
            menu,
            tab,
            folder,
            _events,
        });
        self.lock_drawer();
        cx.notify();
    }

    fn on_tab_menu(&mut self, event: &MenuEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.tab_menu.take() else {
            return;
        };
        match (event, open.tab.root()) {
            (MenuEvent::Picked(0), _) => self.show_page(open.tab, window, cx),
            (MenuEvent::Picked(1), _) => open.folder.iter().for_each(|f| cx.reveal_path(f)),
            (MenuEvent::Picked(_), Some(root)) => self.unlist(root.to_path_buf(), window, cx),
            (MenuEvent::Picked(_), None) => {}
            (MenuEvent::Closed, _) => self.focus_page(window, cx),
        }
        self.unlock_drawer(window, cx);
        cx.notify();
    }

    /// Take the notebook at `root` off the list; its folder stays. If the window shows its page, Home shows instead.
    fn unlist(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let task = super::notebooks::unlist(root.clone(), cx);
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            let _ = this.update_in(cx, |f, window, cx| match done {
                Ok(()) => {
                    let gone = super::tabs::Key::Notebook(root);
                    if f.on_page() && f.lit(cx) == gone {
                        f.go_home(window, cx);
                    }
                    if f.drawer.chosen == gone {
                        f.drawer.chosen = super::tabs::Key::Home;
                    }
                    cx.notify();
                }
                Err(e) => super::chrome::alert(&e, window, cx),
            });
        }));
    }

    /// The "+" tab: ask the OS for a folder, list it as a notebook, and show its page.
    pub(super) fn add_notebook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add".into()),
        });
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = picked.await else {
                return;
            };
            if let Some(folder) = paths.pop() {
                let _ = this.update_in(cx, |f, window, cx| f.list_folder(folder, window, cx));
            }
        }));
    }

    /// List `folder` as a notebook and show its page.
    pub(super) fn list_folder(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let listed = super::notebooks::list_folder(folder, cx);
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let listed = listed.await;
            let _ = this.update_in(cx, |f, window, cx| match listed {
                Ok(root) => f.show_notebook_page(root, window, cx),
                Err(e) => super::chrome::alert(&e, window, cx),
            });
        }));
    }
}
