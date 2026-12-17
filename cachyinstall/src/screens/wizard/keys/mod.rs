//! What each key does to the wizard: the page's form, the packages panes, the progress
//! page, a popup, or the text being edited.

use super::fields;
use super::*;

impl Wizard {
    /// Handles a key.
    pub fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            if self.install.as_ref().is_some_and(|i| i.result.is_none()) {
                self.set_status("the install is running; it can't be stopped safely", true);
            } else {
                self.popup = Some(Popup::ConfirmQuit);
            }
            return;
        }
        let confirming = matches!(self.popup, Some(Popup::ConfirmInstall { .. }));
        if confirming && self.edit.is_some() && k.code != KeyCode::Esc {
            self.edit_key(k);
        } else if self.popup.is_some() {
            self.popup_key(k);
        } else if self.edit.is_some() {
            self.edit_key(k);
        } else if self.page == Page::Install {
            self.install_key(k);
        } else if self.global_key(k) {
        } else if self.page == Page::Packages {
            self.packages_key(k);
        } else {
            self.form_key(k);
        }
    }

    fn global_key(&mut self, k: KeyEvent) -> bool {
        match k.code {
            KeyCode::Tab => self.next_page(true),
            KeyCode::BackTab => self.next_page(false),
            KeyCode::F(2) => self.start_edit(
                EditTarget::SavePath,
                "cachyinstall-answers.toml".into(),
                false,
            ),
            KeyCode::F(1) | KeyCode::Char('?') => self.popup = Some(help()),
            KeyCode::Esc if self.pending_lookup.is_some() => {
                self.cancel_lookup();
            }
            KeyCode::Char('q') | KeyCode::Esc
                if self.packages.filter.is_empty() || self.page != Page::Packages =>
            {
                self.popup = Some(Popup::ConfirmQuit);
            }
            _ => return false,
        }
        true
    }

    fn edit_key(&mut self, k: KeyEvent) {
        let Some(e) = &mut self.edit else { return };
        match k.code {
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                e.buffer.push(c);
                if e.target == EditTarget::Filter {
                    self.packages.filter = e.buffer.clone();
                    self.packages.item = 0;
                }
            }
            KeyCode::Char('u') => {
                e.buffer.clear();
            }
            KeyCode::Backspace => {
                e.buffer.pop();
                if e.target == EditTarget::Filter {
                    self.packages.filter = e.buffer.clone();
                    self.packages.item = 0;
                }
            }
            KeyCode::Esc => {
                if e.target == EditTarget::Filter {
                    self.packages.filter.clear();
                }
                self.edit = None;
            }
            KeyCode::Enter => {
                let e = self.edit.take().expect("edit is set");
                self.commit_edit(e);
            }
            _ => {}
        }
    }

    fn commit_edit(&mut self, e: Edit) {
        match e.target {
            EditTarget::Field(id) => match fields::set_text(self, id, e.buffer) {
                Ok(()) => self.status = None,
                Err(m) => self.set_status(m, true),
            },
            EditTarget::Filter => {
                self.packages.on_items = true;
            }
            EditTarget::Extra => {
                self.session.answers.packages.extra =
                    e.buffer.split_whitespace().map(str::to_owned).collect();
            }
            EditTarget::SavePath => self.save_answers(&e.buffer),
            EditTarget::Search => {
                let q = e.buffer.trim().to_owned();
                if !q.is_empty() {
                    self.set_status(format!("searching for {q}... (Esc to cancel)"), false);
                    self.request = Some(Request::Search(q));
                }
            }
            EditTarget::Confirm => {
                if e.buffer.trim() == "yes" {
                    if let Some(Popup::ConfirmInstall { plan, .. }) = self.popup.take() {
                        self.begin_install(plan);
                    }
                } else {
                    self.popup = None;
                    self.set_status("not confirmed; nothing was changed", false);
                }
            }
        }
    }

    fn form_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(false),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(true),
            KeyCode::Left | KeyCode::Char('h') => self.cycle(false),
            KeyCode::Right | KeyCode::Char('l') => self.cycle(true),
            KeyCode::Char(' ') => self.cycle(true),
            KeyCode::Enter => self.activate(),
            KeyCode::PageUp if self.page == Page::Summary => {
                self.summary_scroll = self.summary_scroll.saturating_sub(5);
            }
            KeyCode::PageDown if self.page == Page::Summary => {
                self.summary_scroll = self.summary_scroll.saturating_add(5);
            }
            KeyCode::Char('K') if self.page == Page::Summary => {
                self.summary_scroll = self.summary_scroll.saturating_sub(1);
            }
            KeyCode::Char('J') if self.page == Page::Summary => {
                self.summary_scroll = self.summary_scroll.saturating_add(1);
            }
            KeyCode::Home if self.page == Page::Summary => {
                self.summary_scroll = 0;
            }
            _ => {}
        }
        // A changed form can have fewer rows (e.g. encryption turned off).
        let n = self.fields().len();
        let c = &mut self.cursor[self.page.index()];
        if *c >= n {
            *c = n.saturating_sub(1);
        }
    }

    fn install_key(&mut self, k: KeyEvent) {
        let Some(i) = &mut self.install else { return };
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => i.scroll = (i.scroll + 1).min(i.log.len()),
            KeyCode::Down | KeyCode::Char('j') => i.scroll = i.scroll.saturating_sub(1),
            KeyCode::PageUp => i.scroll = (i.scroll + 20).min(i.log.len()),
            KeyCode::PageDown => i.scroll = i.scroll.saturating_sub(20),
            KeyCode::Enter if i.result == Some(Ok(())) => {
                if self.session.demo {
                    self.quit = true;
                } else {
                    self.request = Some(Request::Reboot);
                    self.quit = true;
                }
            }
            KeyCode::Char('q') | KeyCode::Esc if i.result.is_some() => self.quit = true,
            _ => {}
        }
    }

    fn popup_key(&mut self, k: KeyEvent) {
        let Some(p) = &mut self.popup else { return };
        match p {
            Popup::Search {
                results,
                picked,
                index,
                ..
            } => {
                let last = results.len().saturating_sub(1);
                match k.code {
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(last),
                    KeyCode::PageUp => *index = index.saturating_sub(15),
                    KeyCode::PageDown => *index = (*index + 15).min(last),
                    KeyCode::Home => *index = 0,
                    KeyCode::End => *index = last,
                    KeyCode::Char(' ') => {
                        if let Some(p) = picked.get_mut(*index) {
                            *p = !*p;
                        }
                    }
                    KeyCode::Enter => {
                        let (r, p) = (results.clone(), picked.clone());
                        self.popup = None;
                        self.apply_search(&r, &p);
                    }
                    KeyCode::Esc => self.popup = None,
                    _ => {}
                }
            }
            Popup::ConfirmQuit => match k.code {
                KeyCode::Char('y') | KeyCode::Enter => self.quit = true,
                _ => self.popup = None,
            },
            Popup::ConfirmMultilib { item, .. } => {
                let item = item.clone();
                self.popup = None;
                if matches!(k.code, KeyCode::Char('y') | KeyCode::Enter) {
                    self.session.answers.multilib = true;
                    self.flip_item(&item);
                    self.set_status("multilib turned on (Welcome page)", false);
                } else {
                    self.set_status("not picked: multilib stays off", false);
                }
            }
            Popup::ConfirmInstall { .. } => {
                // Typing goes to the confirmation edit; Esc here cancels.
                if k.code == KeyCode::Esc {
                    self.popup = None;
                    self.edit = None;
                }
            }
            Popup::Text { lines, scroll, .. } => match k.code {
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    *scroll = (*scroll + 1).min(lines.len().saturating_sub(1))
                }
                KeyCode::PageUp => *scroll = scroll.saturating_sub(20),
                KeyCode::PageDown | KeyCode::Char(' ') => {
                    *scroll = (*scroll + 20).min(lines.len().saturating_sub(1))
                }
                KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                KeyCode::End | KeyCode::Char('G') => *scroll = lines.len().saturating_sub(1),
                _ => self.popup = None,
            },
            Popup::Picker(pk) => {
                let visible = pk.visible();
                let last = visible.len().saturating_sub(1);
                // In a grid, Up/Down move a row and Left/Right a cell.
                let row = if pk.grid {
                    grid_columns(&pk.options, self.width)
                } else {
                    1
                };
                match k.code {
                    KeyCode::Esc => self.popup = None,
                    KeyCode::Up => pk.index = pk.index.saturating_sub(row),
                    KeyCode::Down => pk.index = (pk.index + row).min(last),
                    KeyCode::Left if pk.grid => pk.index = pk.index.saturating_sub(1),
                    KeyCode::Right if pk.grid => pk.index = (pk.index + 1).min(last),
                    KeyCode::Home => pk.index = 0,
                    KeyCode::End => pk.index = last,
                    KeyCode::PageUp => pk.index = pk.index.saturating_sub(15 * row),
                    KeyCode::PageDown => pk.index = (pk.index + 15 * row).min(last),
                    KeyCode::Char(' ') if pk.picked.is_some() => {
                        if let (Some(picked), Some(&o)) = (&mut pk.picked, visible.get(pk.index)) {
                            picked[o] = !picked[o];
                        }
                    }
                    KeyCode::Backspace => {
                        pk.filter.pop();
                        pk.index = 0;
                    }
                    KeyCode::Char(c) => {
                        pk.filter.push(c);
                        pk.index = 0;
                    }
                    KeyCode::Enter => {
                        let pk = pk.clone();
                        self.popup = None;
                        match &pk.picked {
                            Some(picked) => fields::set_multi(self, pk.field, picked),
                            None => {
                                if let Some(&o) = visible.get(pk.index) {
                                    self.choose(pk.field, &pk.options, o);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn packages_key(&mut self, k: KeyEvent) {
        let ncat = self.package_categories().len();
        let items = self.visible_items();
        let p = &mut self.packages;
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => p.on_items = false,
            KeyCode::Right | KeyCode::Char('l') => p.on_items = true,
            KeyCode::Up | KeyCode::Char('k') => {
                if p.on_items {
                    p.item = p.item.saturating_sub(1);
                } else {
                    p.category = p.category.saturating_sub(1);
                    p.item = 0;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if p.on_items {
                    p.item = (p.item + 1).min(items.len().saturating_sub(1));
                } else {
                    p.category = (p.category + 1).min(ncat.saturating_sub(1));
                    p.item = 0;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if p.on_items || !p.filter.is_empty() {
                    if let Some(r) = items.get(p.item).cloned() {
                        self.toggle_item(&r);
                    }
                } else {
                    p.on_items = true;
                }
            }
            KeyCode::Char('/') => {
                let f = p.filter.clone();
                self.start_edit(EditTarget::Filter, f, false);
            }
            KeyCode::Esc => {
                p.filter.clear();
                p.item = 0;
            }
            KeyCode::Char('a') if p.filter.is_empty() => {
                let at = p.category;
                if let Some(cat) = self.package_categories().get(at).cloned()
                    && cat.choice == Choice::Many
                    && cat.id != REQUIRED
                {
                    let refs: Vec<ItemRef> = cat
                        .items
                        .iter()
                        .filter(|i| !i.locked)
                        .map(|i| ItemRef::new(&cat.id, &i.id))
                        .collect();
                    let all = refs.iter().all(|r| self.selection.contains(r));
                    for r in refs {
                        if all {
                            for d in self.session.catalog.dependents(&self.selection, &r) {
                                self.selection.remove(&d);
                            }
                            self.selection.remove(&r);
                        } else {
                            self.selection.insert(r);
                        }
                    }
                    self.selection = self.session.catalog.with_requirements(&self.selection);
                }
            }
            KeyCode::Char('d') => {
                let c = &self.session.catalog;
                self.selection = c.with_requirements(&c.defaults());
                self.set_status("package selection reset to the defaults", false);
            }
            KeyCode::Char('e') => {
                let v = self.session.answers.packages.extra.join(" ");
                self.start_edit(EditTarget::Extra, v, false);
            }
            KeyCode::Char('f') => self.start_edit(EditTarget::Search, String::new(), false),
            KeyCode::Char('D') => {
                let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                    .cloned()
                else {
                    return;
                };
                self.toggle_asdeps(&r);
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                else {
                    return;
                };
                let Some(item) = self
                    .session
                    .catalog
                    .item(r)
                    .filter(|i| !i.dotfiles.is_empty())
                else {
                    self.set_status("this item has no config files", false);
                    return;
                };
                if k.code == KeyCode::Char('c') {
                    self.request = Some(Request::EditConfig(r.clone()));
                } else if libcachyinstall::stage::unstage(item, &mut self.session.context) {
                    self.set_status("edits dropped: the repository's config is installed", false);
                } else {
                    self.set_status("not edited", false);
                }
            }
            KeyCode::Char('i') => {
                if let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                {
                    self.request_info(r);
                }
            }
            KeyCode::Char('n') => self.next_page(true),
            _ => {}
        }
    }
}
