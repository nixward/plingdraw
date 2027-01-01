//! Opening, saving, exporting and printing, and the copies of changes that are not saved.

use super::*;

impl PlingDrawApp {
    /// Opens a file in place of the drawing, which stays if that fails. Anything but a
    /// DrawFile becomes a new drawing without a name.
    pub fn load_file(&mut self, path: &Path) {
        // Before it is read, so that a change in the meantime is noticed.
        let stamp = Stamp::of(path);
        match import::read_file(path) {
            Ok(Contents::Drawing(doc)) => {
                let count = doc.objects.len();
                self.open_drawing(doc, Some(path.to_path_buf()), stamp);
                self.status_message =
                    format!("Loaded {} ({count} top-level objects)", path.display());
            }
            Ok(contents) => {
                self.new_drawing();
                self.add_contents(vec![contents], Some((0, 0)));
                // In a new window, `!Draw` selects nothing and there is nothing to undo.
                self.select = SelectTool::default();
                self.document.history = History::default();
                self.status_message = format!("Loaded {}", path.display());
            }
            Err(error) => {
                self.status_message = format!("Cannot load {}: {error}", path.display());
            }
        }
    }

    fn open_drawing(&mut self, doc: DrawDocument, path: Option<PathBuf>, stamp: Option<Stamp>) {
        self.window.view = View::open(&doc, &self.new_drawing, &self.printer);
        self.document = Document::new(doc.objects, path, stamp);
        self.reset_tools();
    }

    /// Keeps copies of changes that are not saved, and asks about one that a program left
    /// behind when it stopped.
    ///
    /// If a file was opened, that one stays, and the user is only told about the copy.
    pub fn set_recovery(&mut self, recovery: Recovery) {
        if let Some((copy, _)) = recovery.left_behind() {
            if self.document.path().is_none() && !self.has_objects() {
                self.backup.found = Some(copy);
            } else {
                self.status_message
                    .push_str(". There are changes to recover: choose New window");
            }
        }
        self.backup.store = Some(recovery);
    }

    /// Copies the drawing a while after it changed. This is done once the changes have been
    /// drawn, so one that stops the program does not replace the last copy.
    pub(super) fn keep_copy(&mut self, ctx: &egui::Context) {
        if self.quitting || self.backup.store.is_none() {
            return;
        }
        let (now, touched) = ctx.input(|input| (input.time, !input.events.is_empty()));
        if self.backup.next.is_none() && (touched || self.drawn != self.backup.drawn) {
            self.backup.next = Some(now + recovery::INTERVAL);
            self.backup.drawn = self.drawn;
        }
        let Some(due) = self.backup.next else {
            return;
        };
        if now < due {
            ctx.request_repaint_after(Duration::from_secs_f64(due - now));
            return;
        }
        self.backup.next = None;
        if !self.is_modified() {
            self.forget_copy();
            return;
        }
        let drawing = self.copy_of_drawing();
        let path = self.document.path();
        let written = self
            .backup
            .store
            .as_mut()
            .map(|recovery| recovery.write(drawing.to_bytes(), path, self.document.on_disk()));
        if let Some(Err(error)) = written {
            self.status_message = format!("Cannot keep a copy of the changes: {error}");
        }
    }

    /// The drawing as it would be saved now, without completing what is being entered.
    fn copy_of_drawing(&self) -> DrawDocument {
        let mut objects = self.objects().to_vec();
        let line = self.text.preview(&self.document.fonts);
        let line = line.filter(|line| !line.text.is_empty());
        objects.extend(line.map(DrawObject::Text));
        objects.extend(self.draw.clone().finish().map(DrawObject::Path));
        save::document(&objects, &self.document.fonts, &self.window.view, self.tool)
    }

    pub(super) fn forget_copy(&mut self) {
        self.backup.next = None;
        if let Some(recovery) = &mut self.backup.store {
            recovery.clear();
        }
    }

    pub(super) fn recover(&mut self, copy: recovery::Copy) {
        let path = copy.path();
        match import::read_file(&path) {
            Ok(Contents::Drawing(doc)) => {
                let original = copy.original();
                // Older copies do not say which version was changed.
                let stamp = copy.stamp();
                let stamp = stamp.or_else(|| Stamp::of(original.as_deref()?));
                self.open_drawing(doc, original, stamp);
                // So that it counts as changed.
                self.document.was_recovered();
                if let Some(recovery) = &mut self.backup.store {
                    recovery.adopt(copy);
                }
                self.status_message = "Recovered the changes, which are not saved yet".to_owned();
            }
            Ok(_) => {
                self.status_message = format!("{} is not a drawing", path.display());
            }
            Err(error) => {
                self.status_message = format!("Cannot recover {}: {error}", path.display());
            }
        }
    }

    /// Adds files to the drawing in one step, and selects what was in them (`0x164a8`).
    ///
    /// The bottom left of each goes where they were dropped, or if that is `None`, at the bottom
    /// left of what can be seen. Text dropped on a text area replaces its text. `!Draw` uses the origin then, and dropped files replace the
    /// selection: see `docs/fixes.md`.
    pub fn insert_files(&mut self, files: &[PathBuf], dropped_at: Option<Coord>) {
        let is_empty = !self.has_objects();
        let (mut loaded, mut names, mut messages) = (Vec::new(), Vec::new(), Vec::new());
        for path in files {
            let contents = import::read_file(path).and_then(|contents| match &contents {
                Contents::Drawing(doc)
                    if !is_empty && !doc.objects.iter().any(|o| is_pasted(&o)) =>
                {
                    Err(ImportError::Empty)
                }
                _ => Ok(contents),
            });
            match contents {
                Ok(contents) => {
                    loaded.push(contents);
                    names.push(path.display().to_string());
                }
                Err(error) => messages.push(format!("Cannot load {}: {error}", path.display())),
            }
        }
        if !loaded.is_empty() {
            messages.insert(0, format!("Inserted {}", names.join(", ")));
            self.add_contents(loaded, dropped_at);
        }
        self.status_message = messages.join(". ");
    }

    fn add_contents(&mut self, files: Vec<Contents>, dropped_at: Option<Coord>) {
        // `!Draw` abandons what is being entered (`0x8518`): see `docs/fixes.md`.
        self.complete_entry();
        self.cancel();
        self.finish_points(true);
        self.window.last_press = None;
        let was_empty = !self.has_objects();
        let at = dropped_at.unwrap_or_else(|| self.window.view.bottom_left());
        let scale = HitScale::new(self.window.view.zoom().factor().value());
        let objects = &mut self.document.objects;

        let selection_before = std::mem::take(self.select.selection_mut());
        let mut steps = vec![Step::Select(selection_before)];
        let before = objects.len();
        let mut replaced_areas = Vec::new();
        for (index, contents) in files.into_iter().enumerate() {
            let mut added = match contents {
                Contents::Drawing(doc) => {
                    let mut added: Vec<_> = doc.objects.iter().filter(is_pasted).cloned().collect();
                    let first = was_empty && index == 0;
                    if first && self.document.fonts.names().next().is_none() {
                        self.document.fonts = DrawingFonts::new(&doc.objects);
                    } else {
                        renumber_fonts(&mut added, &doc.objects, |name| {
                            self.document.fonts.number(name)
                        });
                    }
                    add_area_fonts(&mut self.document.fonts, &added);
                    if first {
                        // The drawing takes its settings, and nothing is moved. `!Draw` also takes
                        // its name, so saving would replace the file: see `docs/fixes.md`.
                        self.window.view = View::open(&doc, &self.new_drawing, &self.printer);
                        steps.extend(added.iter().map(|_| Step::Add(None)));
                        objects.extend(added);
                        continue;
                    }
                    added
                }
                Contents::Picture(picture) => vec![picture],
                Contents::Line(text) => {
                    vec![import::line(text, &self.style.text, &self.document.fonts)]
                }
                Contents::Area(text, columns) => {
                    // Only areas that were there before, and each only once.
                    let under = dropped_at
                        .and_then(|at| import::text_area_at(&objects[..before], at, scale));
                    let under = under.filter(|under| !replaced_areas.contains(under));
                    let area = import::text_area(&text, columns, under.map(|i| &objects[i]));
                    add_area_fonts(&mut self.document.fonts, std::slice::from_ref(&area));
                    if let Some(under) = under {
                        let area = std::mem::replace(&mut objects[under], area);
                        steps.push(Step::Change(vec![(under, area)]));
                        replaced_areas.push(under);
                        continue;
                    }
                    vec![area]
                }
            };
            import::place(&mut added, at);
            steps.extend(added.iter().map(|_| Step::Add(None)));
            objects.extend(added);
        }

        let selection = self.select.selection_mut();
        for index in (before..objects.len()).chain(replaced_areas) {
            selection.add(index);
        }
        self.document.history.push(Step::All(steps));
        self.redraw();
    }

    /// Inserts files that were dropped on the window, which is at `rect` on the screen.
    pub(super) fn finish_drop(&mut self, ui: &Ui, rect: egui::Rect) {
        let (now, files, moved, latest) = ui.input(|input| {
            let files = input.raw.dropped_files.iter();
            let files: Vec<_> = files.filter_map(|file| file.path.clone()).collect();
            let moved = input.events.iter().rev().find_map(|event| match event {
                Event::PointerMoved(at) => Some(*at),
                _ => None,
            });
            (input.time, files, moved, input.pointer.latest_pos())
        });
        // The prompt is about the drawing as it is, and the window about the selection.
        if self.has_prompt() {
            self.window.dropped = None;
            return;
        }
        if !files.is_empty() {
            let dropped = self.window.dropped.get_or_insert_with(|| Dropped {
                files: Vec::new(),
                time: now,
            });
            dropped.files.extend(files);
        }
        let Some(Dropped { time, .. }) = self.window.dropped else {
            return;
        };
        // X11 does not report the pointer while files are dragged, only just after.
        let left = time + DROP_WAIT - now;
        if moved.is_none() && left > 0.0 {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        let at = moved.or(latest).map_or((0, 0), |position| {
            pointer_in(&self.window.view, rect, rect.clamp(position)).snapped
        });
        if let Some(dropped) = self.window.dropped.take() {
            self.insert_files(&dropped.files, Some(at));
            ui.ctx().request_repaint();
        }
    }

    /// Replaces the window that asks where to save.
    pub fn set_ask_where_to_save(
        &mut self,
        ask: impl Fn(&Request) -> Chosen + Send + Sync + 'static,
    ) {
        self.files.ask_where_to_save = Arc::new(ask);
    }

    /// Replaces the window that asks what to open.
    pub fn set_ask_what_to_open(
        &mut self,
        ask: impl Fn(&Request) -> Chosen + Send + Sync + 'static,
    ) {
        self.files.ask_what_to_open = Arc::new(ask);
    }

    /// Replaces the desktop's print window.
    pub fn set_print(
        &mut self,
        print: impl Fn(&Job) -> Result<bool, PrintError> + Send + Sync + 'static,
    ) {
        self.files.print = Arc::new(print);
    }

    /// Whether anything would be lost without saving, which includes what is being entered.
    pub fn is_modified(&self) -> bool {
        let typed = self.text.preview(&self.document.fonts);
        typed.is_some_and(|line| !line.text.is_empty())
            || self.draw.clone().finish().is_some()
            || self.document.is_modified()
    }

    /// Replaces the window that asks what to insert.
    pub fn set_ask_what_to_insert(
        &mut self,
        ask: impl Fn(&Request) -> Chosen + Send + Sync + 'static,
    ) {
        self.files.ask_what_to_insert = Arc::new(ask);
    }

    /// Saves the drawing as a DrawFile. Returns whether it worked.
    ///
    /// The zoom and grid are those of the window in use. `!Draw` takes them from the window that
    /// was opened last (`0x1449c`): see `docs/fixes.md`.
    pub fn save_file(&mut self, path: &Path) -> bool {
        // The line being typed is not one of the objects yet.
        self.complete_entry();
        self.update_boxes();
        let document = save::document(
            self.objects(),
            &self.document.fonts,
            &self.window.view,
            self.tool,
        );
        match save::write_file(path, &document.to_bytes()) {
            Ok(stamp) => {
                self.document.saved_to(path, stamp);
                self.forget_copy();
                self.status_message = format!("Saved {}", path.display());
                true
            }
            Err(error) => {
                self.fail(format!("Cannot save {}: {error}", path.display()));
                false
            }
        }
    }

    /// Saves, then leaves the drawing if that is what the user wanted to do.
    pub(super) fn save_and_leave(&mut self, ctx: &egui::Context, path: &Path) {
        let leaving = self.after_saving.take();
        if self.save_file(path)
            && let Some(leaving) = leaving
        {
            self.leave(ctx, leaving);
        }
    }

    /// Saves to the same file as before, or asks where if there is none. Asks first if another
    /// program has changed the file.
    pub(super) fn save(&mut self, ctx: &egui::Context) {
        match self.document.path().map(Path::to_path_buf) {
            // The user is already choosing another file.
            _ if self.files.save_as.is_some() => {}
            Some(_) if self.document.changed_on_disk() => self.changed_prompt = true,
            Some(path) => self.save_and_leave(ctx, &path),
            None => self.save_as(ctx),
        }
    }

    /// Asks where to save (`F3`). The window goes on working until there is an answer.
    pub(super) fn save_as(&mut self, ctx: &egui::Context) {
        if self.files.save_as.is_some() {
            return;
        }
        self.files.asked_in = self.window.id;
        self.files.save_as =
            Some(self.ask_for_file(&self.files.ask_where_to_save, self.start_path(), ctx));
    }

    /// Asks what to open (`F2` or `^O`). The drawing stays until there is an answer, and after that if
    /// the file cannot be opened.
    pub(super) fn open(&mut self, ctx: &egui::Context) {
        self.ask_what_to_load(Loading::Open, ctx);
    }

    /// Asks what to add to the drawing (`⇧F2`).
    pub(super) fn insert(&mut self, ctx: &egui::Context) {
        self.ask_what_to_load(Loading::Insert, ctx);
    }

    fn ask_what_to_load(&mut self, loading: Loading, ctx: &egui::Context) {
        // One window at a time.
        if self.files.open.is_none() && self.files.save_as.is_none() && self.files.export.is_none()
        {
            let ask = match loading {
                Loading::Open => &self.files.ask_what_to_open,
                Loading::Insert => &self.files.ask_what_to_insert,
            };
            self.files.asked_in = self.window.id;
            self.files.open = Some((loading, self.ask_for_file(ask, self.start_path(), ctx)));
        }
    }

    /// The drawing's file, or the name suggested for one.
    fn start_path(&self) -> PathBuf {
        let path = self.document.path();
        path.unwrap_or(Path::new(DEFAULT_NAME)).to_path_buf()
    }

    /// The window in use, for those of the desktop to stay in front of. `egui` only says what the
    /// first one is.
    fn parent(&self) -> Option<Parent> {
        let parent = self.files.parent.as_ref();
        parent.filter(|_| self.window.id == 0).cloned()
    }

    fn ask_for_file(&self, ask: &Arc<AskForFile>, start: PathBuf, ctx: &egui::Context) -> Answer {
        let (sender, answer) = channel();
        let ask = Arc::clone(ask);
        let parent = self.parent();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Nobody is waiting if the drawing was replaced.
            let _ = sender.send(ask(&Request { start, parent }));
            ctx.request_repaint();
        });
        answer
    }

    /// Opens or inserts the file if the user has chosen one.
    pub(super) fn finish_open(&mut self, ctx: &egui::Context) {
        // The user may still be deciding what to do with this drawing for another reason.
        if self.has_prompt() || self.files.save_as.is_some() {
            return;
        }
        let Some((loading, answer)) = &self.files.open else {
            return;
        };
        let loading = *loading;
        let path = match chosen(answer, "what to open") {
            None => return,
            Some(Ok(path)) => path,
            Some(Err(error)) => {
                self.fail(error);
                None
            }
        };
        self.files.open = None;
        if let Some(path) = path {
            match loading {
                Loading::Open => self.ask_to_leave(ctx, Leaving::Open(path)),
                Loading::Insert => self.insert_files(&[path], None),
            }
        }
        // This frame has already been drawn.
        ctx.request_repaint();
    }

    /// Saves if the user has said where.
    pub(super) fn finish_save_as(&mut self, ctx: &egui::Context) {
        let Some(answer) = &self.files.save_as else {
            return;
        };
        let path = match chosen(answer, "where to save") {
            None => return,
            Some(Ok(path)) => path,
            Some(Err(error)) => {
                self.fail(error);
                None
            }
        };
        self.files.save_as = None;
        match path {
            Some(path) => self.save_and_leave(ctx, &path),
            None => self.after_saving = None,
        }
    }

    /// Makes a file for other programs. It does not count as saving the drawing. Returns whether
    /// it worked.
    pub fn export_file(&mut self, path: &Path, format: Format) -> bool {
        // As when saving, the line being typed is part of the drawing.
        self.complete_entry();
        self.update_boxes();
        let exported = export(self.objects(), &self.document.fonts, path, format);
        let worked = exported.is_ok();
        self.report(exported);
        worked
    }

    /// Says that something was done, or that it was not.
    fn report(&mut self, result: Result<String, String>) {
        match result {
            Ok(message) => self.status_message = message,
            Err(error) => self.fail(error),
        }
    }

    /// Says that something did not work in a window, as it is easy to miss in the status bar.
    fn fail(&mut self, error: String) {
        self.status_message.clone_from(&error);
        self.failure = Some(error);
    }

    /// The same without making the user wait, as a large picture can take seconds. Changes in the
    /// meantime are not in the file.
    fn start_export(&mut self, ctx: &egui::Context, path: PathBuf, format: Format) {
        self.complete_entry();
        self.update_boxes();
        self.status_message = format!("Exporting {}", path.display());
        let (objects, fonts) = (self.objects().to_vec(), self.document.fonts.clone());
        let (sender, result) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(export(&objects, &fonts, &path, format));
            ctx.request_repaint();
        });
        self.files.exporting = Some(result);
    }

    pub(super) fn finish_exporting(&mut self) {
        let Some(result) = &self.files.exporting else {
            return;
        };
        let exported = match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(exported) => exported,
            Err(TryRecvError::Disconnected) => Err("Cannot export".to_owned()),
        };
        self.files.exporting = None;
        self.report(exported);
    }

    /// Asks where to export.
    pub(super) fn export(&mut self, ctx: &egui::Context, format: Format) {
        let start = format.file_name(&self.start_path());
        self.ask_where_to_export(ctx, Exporting::Picture(format), start);
    }

    /// Asks where to save part of the drawing, if there is anything like it in the selection.
    pub(super) fn save_part(&mut self, ctx: &egui::Context, part: SavedPart) {
        self.update_boxes();
        match part.contents(
            self.objects(),
            self.select.selection(),
            &self.document.fonts,
        ) {
            Ok(file) => {
                let start = part.file_name(&self.start_path());
                self.ask_where_to_export(ctx, Exporting::Part(file), start);
            }
            Err(error) => self.status_message = error.to_string(),
        }
    }

    fn ask_where_to_export(&mut self, ctx: &egui::Context, what: Exporting, start: PathBuf) {
        if self.files.exporting.is_some() {
            self.status_message = "Wait until the last export is done".to_owned();
            return;
        }
        // One window at a time.
        if self.files.open.is_none() && self.files.save_as.is_none() && self.files.export.is_none()
        {
            let answer = self.ask_for_file(&self.files.ask_where_to_save, start, ctx);
            self.files.asked_in = self.window.id;
            self.files.export = Some((what, answer));
        }
    }

    /// Exports if the user has said where.
    pub(super) fn finish_export(&mut self, ctx: &egui::Context) {
        let Some((_, answer)) = &self.files.export else {
            return;
        };
        let path = match chosen(answer, "where to export") {
            None => return,
            Some(Ok(path)) => path,
            Some(Err(error)) => {
                self.fail(error);
                None
            }
        };
        let (Some((what, _)), Some(path)) = (self.files.export.take(), path) else {
            return;
        };
        match what {
            Exporting::Picture(format) => self.start_export(ctx, path, format),
            Exporting::Part(file) => match save::write_file(&path, &file) {
                Ok(_) => self.status_message = format!("Saved {}", path.display()),
                Err(error) => self.fail(format!("Cannot save {}: {error}", path.display())),
            },
        }
    }

    /// Prints the page inside the outer paper limits, as in `!Draw`, at its real size.
    pub(super) fn print(&mut self, ctx: &egui::Context) {
        if self.files.printing.is_some() {
            return;
        }
        self.complete_entry();
        self.update_boxes();
        let paper = self.window.view.paper();
        let page = paper.outer_limits();
        let pdf = match page_pdf(self.objects(), &self.document.fonts, page) {
            Ok(pdf) => pdf,
            Err(ExportError::Empty) => {
                self.status_message = "Nothing to print".to_owned();
                return;
            }
            Err(error) => {
                self.status_message = format!("Cannot print: {error}");
                return;
            }
        };
        let size = paper.size().filter(|_| page == paper.sheet());
        let millimetres = |from: i32, to: i32| {
            (f64::from(to) - f64::from(from)) / f64::from(UNITS_PER_INCH) * 25.4
        };
        let title = self.start_path();
        let title = title.file_name().unwrap_or_default().to_string_lossy();
        let parent = self.parent().as_ref().map(Parent::portal_name);
        let job = Job {
            title: title.into_owned(),
            parent: parent.unwrap_or_default(),
            paper: size.map(|size| format!("iso_{size:?}").to_ascii_lowercase()),
            size: (millimetres(page.x0, page.x1), millimetres(page.y0, page.y1)),
            pdf,
        };
        let (sender, result) = channel();
        let (print, ctx) = (Arc::clone(&self.files.print), ctx.clone());
        std::thread::spawn(move || {
            // Nobody is waiting if the app was closed.
            let _ = sender.send(print(&job));
            ctx.request_repaint();
        });
        self.files.printing = Some(result);
    }

    pub(super) fn finish_print(&mut self) {
        let Some(result) = &self.files.printing else {
            return;
        };
        let error = match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(printed)) => {
                if printed {
                    self.status_message = "Sent to the printer".to_owned();
                }
                None
            }
            Ok(Err(error)) => Some(error),
            Err(TryRecvError::Disconnected) => Some(PrintError::NoAnswer),
        };
        if let Some(error) = error {
            self.status_message = format!("Cannot print: {error}");
        }
        self.files.printing = None;
    }

    /// Leaves the drawing, or asks first if it has changes that are not saved.
    pub(super) fn ask_to_leave(&mut self, ctx: &egui::Context, leaving: Leaving) {
        if self.is_modified() {
            self.unsaved_prompt = Some(leaving);
        } else {
            self.leave(ctx, leaving);
        }
    }

    pub(super) fn leave(&mut self, ctx: &egui::Context, leaving: Leaving) {
        match leaving {
            Leaving::New => self.new_drawing(),
            Leaving::Open(path) => self.load_file(&path),
            Leaving::Quit => {
                self.quitting = true;
                // The program would end before the file is complete.
                if let Some(result) = self.files.exporting.take() {
                    let _ = result.recv();
                }
                self.forget_copy();
                // Which closes the others too.
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }
}

/// Exports to a file. What to tell the user is returned if it worked, and also if not.
fn export(
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    path: &Path,
    format: Format,
) -> Result<String, String> {
    let exported = format.export(objects, fonts);
    exported
        .map_err(|error| error.to_string())
        .and_then(|file| save::write_file(path, &file).map_err(|error| error.to_string()))
        .map(|_| format!("Exported {}", path.display()))
        .map_err(|error| format!("Cannot export {}: {error}", path.display()))
}

/// What the user chose, if they have, or an error for them if they could not be asked.
fn chosen(answer: &Answer, what: &str) -> Option<Result<Option<PathBuf>, String>> {
    match answer.try_recv() {
        Ok(Ok(path)) => Some(Ok(path)),
        Ok(Err(error)) => Some(Err(format!("Cannot ask {what}: {error}"))),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(format!("Cannot ask {what}"))),
    }
}

/// Adds the fonts that text areas ask for by name, so that they are saved with the drawing.
pub(super) fn add_area_fonts(fonts: &mut DrawingFonts, objects: &[DrawObject]) {
    for object in objects {
        match object {
            DrawObject::Group(group) => add_area_fonts(fonts, &group.children),
            DrawObject::Raw {
                object_type: TEXT_AREA,
                payload,
                ..
            } => {
                for name in font_names(payload) {
                    fonts.number(&name);
                }
            }
            _ => {}
        }
    }
}
