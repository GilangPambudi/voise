#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("Voise's installer is for Windows.");
}

#[cfg(windows)]
mod setup {
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use voise_setup::gui::{CANCEL, Handler, Icon, Page, Ui, error, pick_folder, run, show};
    use voise_setup::sys::{
        Access, CableOutcome, check_writable, close_running, create_shortcut, default_dir,
        desktop_link, init_com, install_vbcable, installed_version, launch, open_url,
        refresh_icons, register_uninstaller, registered_dir, remove_old_uninstallers,
        run_elevated, running_from, start_menu_link, system_dlls_only, vbcable_installed,
    };
    use voise_setup::{
        APP, CABLE_PAGE, EXE, Options, UNINSTALLER, VERSION, archive, older, quote_arg,
    };

    const TITLE: &str = "Voise Setup";

    #[derive(Clone)]
    struct Payload {
        file: PathBuf,
        voise: archive::Entry,
        uninstaller: archive::Entry,
    }

    impl Payload {
        fn open() -> Result<Self, String> {
            let file = std::env::current_exe().map_err(|e| e.to_string())?;
            let entries = archive::entries(&file).map_err(|e| {
                format!("This installer couldn't read itself ({e}). Download it again.")
            })?;
            let find = |name: &str| entries.iter().find(|e| e.name == name).cloned();
            let (Some(voise), Some(uninstaller)) = (find(EXE), find(UNINSTALLER)) else {
                return Err("This installer has no Voise inside it. Download it again from the Voise releases page.".into());
            };
            Ok(Self {
                file,
                voise,
                uninstaller,
            })
        }

        fn size(&self) -> u64 {
            self.voise.size + self.uninstaller.size
        }
    }

    #[derive(Clone)]
    struct Plan {
        dir: PathBuf,
        desktop: bool,
        machine: bool,
        cable: bool,
    }

    enum Failure {
        Cancelled,
        Error(String),
    }

    struct Outcome {
        cable: Option<CableOutcome>,
    }

    #[derive(Default)]
    struct Job {
        progress: AtomicU32,
        cancel: AtomicBool,
        status: Mutex<String>,
        result: Mutex<Option<Result<Outcome, Failure>>>,
    }

    fn span(range: (u32, u32), done: u64, total: u64) -> u32 {
        let (from, to) = range;
        from + ((to - from) as u64 * done.min(total) / total.max(1)) as u32
    }

    fn unpack(
        archive_file: &Path,
        entry: &archive::Entry,
        path: &Path,
        job: &Job,
        range: (u32, u32),
        cancellable: bool,
    ) -> Result<(), Failure> {
        let failed =
            |e: std::io::Error| Failure::Error(format!("Couldn't write {}: {e}", path.display()));
        let damaged = |e: std::io::Error| {
            Failure::Error(format!("This installer is damaged ({e}). Download it again."))
        };
        let new = path.with_extension("new");
        let write = || -> Result<(), Failure> {
            let total = entry.size.max(1);
            let mut source = archive::Reader::open(archive_file, entry).map_err(damaged)?;
            let mut file = std::fs::File::create(&new).map_err(failed)?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut done = 0u64;
            loop {
                if cancellable && job.cancel.load(Ordering::Relaxed) {
                    return Err(Failure::Cancelled);
                }
                let n = source.read(&mut buf).map_err(damaged)?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n]).map_err(failed)?;
                done += n as u64;
                job.progress.store(span(range, done, total), Ordering::Relaxed);
            }
            file.flush().map_err(failed)
        };
        let swap = || -> std::io::Result<()> {
            let old = path.with_extension("old");
            let _ = std::fs::remove_file(&old);
            if path.exists() && std::fs::remove_file(path).is_err() {
                std::fs::rename(path, &old)?;
            }
            std::fs::rename(&new, path)
        };
        let result = write().and_then(|()| swap().map_err(failed));
        if result.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        result
    }

    fn put_files(
        payload: &Payload,
        plan: &Plan,
        close_voise: bool,
        job: &Job,
        end: u32,
    ) -> Result<(), Failure> {
        let dir = &plan.dir;
        std::fs::create_dir_all(dir)
            .map_err(|e| Failure::Error(format!("Couldn't create {}: {e}", dir.display())))?;
        if close_voise {
            close_running(dir);
        }
        let exe = dir.join(EXE);
        let (voise_end, uninstaller_end) = (end * 9 / 10, end * 95 / 100);
        unpack(&payload.file, &payload.voise, &exe, job, (0, voise_end), true)?;
        unpack(
            &payload.file,
            &payload.uninstaller,
            &dir.join(UNINSTALLER),
            job,
            (voise_end, uninstaller_end),
            false,
        )?;
        let start = start_menu_link(plan.machine)
            .ok_or(Failure::Error("Couldn't find the Start menu folder.".into()))?;
        create_shortcut(&start, &exe).map_err(|e| {
            Failure::Error(format!("Couldn't create the Start menu shortcut: {e}"))
        })?;
        if plan.desktop
            && let Some(link) = desktop_link(plan.machine)
        {
            let _ = create_shortcut(&link, &exe);
        }
        let size_kb = (payload.size() / 1024) as u32;
        register_uninstaller(dir, size_kb, plan.machine)
            .map_err(|e| Failure::Error(format!("Couldn't add Voise to Installed apps: {e}")))?;
        refresh_icons();
        job.progress.store(uninstaller_end, Ordering::Relaxed);
        Ok(())
    }

    fn install_voise(
        payload: &Payload,
        plan: &Plan,
        close_voise: bool,
        job: &Job,
        end: u32,
    ) -> Result<(), Failure> {
        let updating = plan.dir.join(EXE).exists();
        let result = put_files(payload, plan, close_voise, job, end);
        if result.is_err() && !updating {
            for name in [EXE, UNINSTALLER] {
                let _ = std::fs::remove_file(plan.dir.join(name));
            }
            if let Some(link) = start_menu_link(plan.machine) {
                let _ = std::fs::remove_file(link);
            }
            let _ = std::fs::remove_dir(&plan.dir);
        }
        result
    }

    fn install(
        payload: &Payload,
        plan: &Plan,
        close_voise: bool,
        job: &Job,
    ) -> Result<Outcome, Failure> {
        let voise_end = if plan.cable { 400 } else { 1000 };
        install_voise(payload, plan, close_voise, job, voise_end)?;
        let cable = if plan.cable && !job.cancel.load(Ordering::Relaxed) {
            Some(install_vbcable(&job.cancel, &|text, permille| {
                if let Ok(mut status) = job.status.lock() {
                    *status = text.to_string();
                }
                job.progress.store(
                    span((voise_end, 1000), u64::from(permille), 1000),
                    Ordering::Relaxed,
                );
            }))
        } else {
            None
        };
        job.progress.store(1000, Ordering::Relaxed);
        Ok(Outcome { cable })
    }

    fn spawn_install(payload: Payload, plan: Plan, close_voise: bool, job: Arc<Job>) {
        std::thread::spawn(move || {
            init_com();
            let result = install(&payload, &plan, close_voise, &job);
            if let Ok(mut slot) = job.result.lock() {
                *slot = Some(result);
            }
        });
    }

    fn relaunch_elevated(plan: &Plan, offer_launch: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut args = format!(
            "--elevated --auto --dir {}",
            quote_arg(&plan.dir.display().to_string())
        );
        args.push_str(if plan.desktop {
            " --desktop"
        } else {
            " --no-desktop"
        });
        args.push_str(if plan.cable {
            " --vbcable"
        } else {
            " --no-vbcable"
        });
        if !offer_launch {
            args.push_str(" --no-launch");
        }
        run_elevated(&exe, &args, None, false).map(|_| ())
    }

    const INSTALL: i32 = 100;
    const BROWSE: i32 = 101;
    const FINISH: i32 = 102;
    const CLOSE: i32 = 103;
    const BACK: i32 = 104;
    const OPEN_CABLE: i32 = 105;
    const CONTINUE: i32 = 106;

    enum Stage {
        Folder,
        Cable,
        Installing(Arc<Job>),
        CableFailed,
        Done,
        Failed,
        Relaunched,
    }

    struct Wizard {
        payload: Payload,
        dir: PathBuf,
        updating: bool,
        machine: bool,
        desktop: bool,
        cable_present: bool,
        cable_install: bool,
        offer_launch: bool,
        launch: bool,
        stage: Stage,
        outcome: Option<Outcome>,
        status_shown: String,
    }

    impl Wizard {
        fn plan(&self) -> Plan {
            Plan {
                dir: self.dir.clone(),
                desktop: self.desktop,
                machine: self.machine,
                cable: !self.cable_present && self.cable_install,
            }
        }

        fn go_label(&self) -> &'static str {
            if !self.updating {
                return "Install";
            }
            match installed_version(&self.dir) {
                Some(old) if older(&old, VERSION) => "Update",
                Some(old) if older(VERSION, &old) => "Replace",
                Some(_) => "Reinstall",
                None => "Update",
            }
        }

        fn folder_page(&self) -> Page {
            let mb = self.payload.size().div_ceil(1024 * 1024);
            let folder = format!("Folder: {}", self.dir.display());
            let cable = if self.cable_present {
                "VB-CABLE detected."
            } else {
                "VB-CABLE was not found; the next step offers to install it."
            };
            let scope = if self.machine {
                "Voise is installed for all users on this PC."
            } else {
                "Voise is installed for your Windows account only, so no administrator rights are needed."
            };
            let (heading, text) = if self.updating {
                let running = if running_from(&self.dir).is_empty() {
                    ""
                } else {
                    "\n\nVoise is open: it is closed first."
                };
                let kept = "Your settings are kept.";
                let (heading, about) = match installed_version(&self.dir) {
                    Some(old) if older(&old, VERSION) => (
                        format!("Update {APP} to version {VERSION}"),
                        format!("Version {old} is installed here. {kept}"),
                    ),
                    Some(old) if older(VERSION, &old) => (
                        format!("Go back to {APP} {VERSION}?"),
                        format!(
                            "A newer version, {old}, is installed here. This setup replaces it with the older {VERSION}. {kept}"
                        ),
                    ),
                    Some(_) => (
                        format!("Reinstall {APP} {VERSION}"),
                        format!("This version is already installed here; its files are replaced. {kept}"),
                    ),
                    None => (
                        format!("Update {APP} to version {VERSION}"),
                        format!("{APP} is already installed here. {kept}"),
                    ),
                };
                (
                    heading,
                    format!("{about}\n\n{folder}\n{cable}{running}"),
                )
            } else {
                (
                    format!("Install {APP} {VERSION}"),
                    format!("{scope} It takes {mb} MB.\n\n{folder}\n{cable}"),
                )
            };
            let go = if self.cable_present {
                self.go_label()
            } else {
                "Next"
            };
            Page::new(Icon::App, heading, text)
                .button(INSTALL, go)
                .button(BROWSE, "Change folder…")
                .button(CANCEL, "Cancel")
                .checkbox("Add a desktop shortcut", self.desktop)
        }

        fn cable_page(&self) -> Page {
            let text = "Install VB-CABLE Virtual Audio Device by VB-Audio Software (donationware, needed so Discord and games can hear Voise). It is downloaded from vb-audio.com and installed with VB-Audio's own setup. If you find it useful, support VB-Audio at <a href=\"https://vb-audio.com/Cable/\">vb-audio.com/Cable</a>.\n\nVB-Audio's setup opens in its own window and asks Windows for permission. A restart may be needed afterwards. Untick the box to skip it and install VB-CABLE yourself later.";
            Page::new(Icon::App, "VB-CABLE virtual audio device", text)
                .links()
                .button(INSTALL, self.go_label())
                .button(BACK, "Back")
                .button(CANCEL, "Cancel")
                .checkbox(
                    "Install VB-CABLE Virtual Audio Device by VB-Audio Software",
                    self.cable_install,
                )
        }

        fn installing_page(&self) -> Page {
            let heading = if self.updating {
                format!("Updating {APP}…")
            } else {
                format!("Installing {APP}…")
            };
            Page::new(
                Icon::App,
                heading,
                format!("Copying files to {}", self.dir.display()),
            )
            .progress()
            .button(CANCEL, "Cancel")
        }

        fn finished_page(&self) -> Page {
            let mut text = if self.desktop {
                "You'll find it in the Start menu and on your desktop.".to_string()
            } else {
                "You'll find it in the Start menu.".to_string()
            };
            let cable = self.outcome.as_ref().and_then(|o| o.cable.as_ref());
            let note = match cable {
                Some(CableOutcome::Installed) => {
                    "VB-CABLE is installed. If Voise or Discord doesn't list it yet, restart Windows."
                }
                Some(CableOutcome::Finished) => {
                    "VB-Audio's setup has closed. If VB-CABLE doesn't show up in Voise, finish its installation or restart Windows: a restart may be needed."
                }
                Some(CableOutcome::Cancelled) => {
                    "VB-CABLE was not installed. Voise needs it so Discord and games can hear you: get it at vb-audio.com/Cable."
                }
                Some(CableOutcome::Failed(_)) => {
                    "VB-CABLE was not installed. Voise needs it so Discord and games can hear you: get it at vb-audio.com/Cable."
                }
                None if self.cable_present => "VB-CABLE is already installed.",
                None => {
                    "VB-CABLE was not installed. Voise needs it so Discord and games can hear you: get it at vb-audio.com/Cable."
                }
            };
            text.push_str("\n\n");
            text.push_str(note);
            let page = Page::new(Icon::App, format!("{APP} {VERSION} is installed"), text)
                .button(FINISH, "Finish");
            if self.offer_launch {
                page.checkbox(&format!("Launch {APP}"), self.launch)
            } else {
                page
            }
        }

        fn cable_failed_page(message: &str) -> Page {
            Page::new(
                Icon::Warning,
                "VB-CABLE wasn't installed",
                format!(
                    "{message}\n\nVoise is installed. It needs a virtual audio device so Discord and games can hear you: you can get VB-CABLE yourself at vb-audio.com/Cable."
                ),
            )
            .button(OPEN_CABLE, "Open vb-audio.com/Cable")
            .button(CONTINUE, "Continue")
        }

        fn begin(&mut self, ui: &Ui) {
            let job = Arc::new(Job::default());
            spawn_install(self.payload.clone(), self.plan(), true, job.clone());
            self.stage = Stage::Installing(job);
            ui.navigate(self.installing_page());
        }

        fn elevate(&mut self) -> bool {
            let ask = Page::new(
                Icon::Warning,
                "Administrator permission needed",
                format!(
                    "Your Windows account can't change {}.\n\nSetup restarts with administrator rights to install there, and Windows asks for your permission. Voise is then installed for all users.",
                    self.dir.display()
                ),
            )
            .button(1, "Continue")
            .button(CANCEL, "Cancel");
            if show(ask).0 != 1 {
                return false;
            }
            match relaunch_elevated(&self.plan(), self.offer_launch) {
                Ok(()) => {
                    self.stage = Stage::Relaunched;
                    true
                }
                Err(e) => {
                    error(
                        TITLE,
                        "Setup couldn't restart",
                        &format!("Windows didn't allow it: {e}"),
                    );
                    false
                }
            }
        }

        fn start(&mut self, ui: &Ui) -> bool {
            match check_writable(&self.dir) {
                Access::Granted => {
                    self.begin(ui);
                    false
                }
                Access::Denied if !self.machine => self.elevate(),
                Access::Denied => {
                    error(
                        TITLE,
                        "This folder can't be used",
                        &format!("{} can't be written to.", self.dir.display()),
                    );
                    false
                }
                Access::Failed(e) => {
                    error(
                        TITLE,
                        "This folder can't be used",
                        &format!("{}: {e}", self.dir.display()),
                    );
                    false
                }
            }
        }
    }

    impl Handler for Wizard {
        fn clicked(&mut self, ui: &Ui, button: i32) -> bool {
            match (&self.stage, button) {
                (Stage::Folder, INSTALL) => {
                    if self.cable_present {
                        self.start(ui)
                    } else {
                        self.stage = Stage::Cable;
                        ui.navigate(self.cable_page());
                        false
                    }
                }
                (Stage::Folder, BROWSE) => {
                    if let Some(mut picked) = pick_folder(ui.hwnd(), &self.dir) {
                        let own = picked
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(APP));
                        if !own && !picked.join(EXE).exists() {
                            picked.push(APP);
                        }
                        self.dir = picked;
                        self.updating = self.dir.join(EXE).exists();
                        ui.navigate(self.folder_page());
                    }
                    false
                }
                (Stage::Cable, INSTALL) => self.start(ui),
                (Stage::Cable, BACK) => {
                    self.stage = Stage::Folder;
                    ui.navigate(self.folder_page());
                    false
                }
                (Stage::Installing(job), CANCEL) => {
                    job.cancel.store(true, Ordering::Relaxed);
                    ui.enable(CANCEL, false);
                    false
                }
                (Stage::CableFailed, OPEN_CABLE) => {
                    open_url(CABLE_PAGE);
                    false
                }
                (Stage::CableFailed, CONTINUE) => {
                    self.stage = Stage::Done;
                    ui.navigate(self.finished_page());
                    false
                }
                _ => true,
            }
        }

        fn checkbox(&mut self, ticked: bool) {
            match self.stage {
                Stage::Folder => self.desktop = ticked,
                Stage::Cable => self.cable_install = ticked,
                Stage::Done => self.launch = ticked,
                _ => {}
            }
        }

        fn link(&mut self, url: &str) {
            if url.starts_with("https://vb-audio.com/") {
                open_url(url);
            }
        }

        fn tick(&mut self, ui: &Ui) {
            let Stage::Installing(job) = &self.stage else {
                return;
            };
            ui.set_progress(job.progress.load(Ordering::Relaxed));
            let status = job
                .status
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            if !status.is_empty() && status != self.status_shown {
                ui.set_text(&status);
                self.status_shown = status;
            }
            let Some(result) = job.result.lock().ok().and_then(|mut r| r.take()) else {
                return;
            };
            let not_done = if self.updating {
                format!("{APP} wasn't updated")
            } else {
                format!("{APP} wasn't installed")
            };
            match result {
                Ok(outcome) => {
                    let failure = match &outcome.cable {
                        Some(CableOutcome::Failed(message)) => Some(message.clone()),
                        _ => None,
                    };
                    self.outcome = Some(outcome);
                    match failure {
                        Some(message) => {
                            ui.navigate(Self::cable_failed_page(&message));
                            self.stage = Stage::CableFailed;
                        }
                        None => {
                            self.stage = Stage::Done;
                            ui.navigate(self.finished_page());
                        }
                    }
                }
                Err(Failure::Cancelled) => {
                    self.stage = Stage::Failed;
                    let text = if self.updating {
                        "Setup was cancelled. The installed version is unchanged."
                    } else {
                        "Setup was cancelled. Nothing was installed."
                    };
                    ui.navigate(Page::new(Icon::Info, not_done, text).button(CLOSE, "Close"));
                }
                Err(Failure::Error(e)) => {
                    self.stage = Stage::Failed;
                    ui.navigate(Page::new(Icon::Error, not_done, e).button(CLOSE, "Close"));
                }
            }
        }
    }

    pub fn main() {
        system_dlls_only();
        let opts = Options::from_args();
        init_com();
        remove_old_uninstallers();
        let payload = match Payload::open() {
            Ok(payload) => payload,
            Err(e) => {
                if !opts.silent {
                    error(TITLE, &format!("{APP} can't be installed"), &e);
                }
                std::process::exit(2);
            }
        };
        let installed = registered_dir()
            .map(|(dir, _)| dir)
            .filter(|d| d.join(EXE).exists());
        let Some(dir) = opts.dir.clone().or(installed).or_else(default_dir) else {
            if !opts.silent {
                error(
                    TITLE,
                    &format!("{APP} can't be installed"),
                    "Couldn't find your local Programs folder.",
                );
            }
            std::process::exit(1);
        };
        let updating = dir.join(EXE).exists();
        let desktop = opts.desktop.unwrap_or_else(|| {
            updating
                && [false, true]
                    .into_iter()
                    .any(|machine| desktop_link(machine).is_some_and(|l| l.exists()))
        });
        let cable_present = vbcable_installed();
        if opts.silent {
            let plan = Plan {
                dir,
                desktop,
                machine: opts.elevated,
                cable: !cable_present && opts.vbcable == Some(true),
            };
            let code = match check_writable(&plan.dir) {
                Access::Granted => {
                    if install(&payload, &plan, false, &Job::default()).is_ok() {
                        0
                    } else {
                        1
                    }
                }
                Access::Denied => 5,
                Access::Failed(_) => 1,
            };
            std::process::exit(code);
        }
        let mut wizard = Wizard {
            payload,
            dir,
            updating,
            machine: opts.elevated,
            desktop,
            cable_present,
            cable_install: opts.vbcable.unwrap_or(true),
            offer_launch: !opts.no_launch,
            launch: true,
            stage: Stage::Folder,
            outcome: None,
            status_shown: String::new(),
        };
        let first = if opts.auto {
            let job = Arc::new(Job::default());
            spawn_install(wizard.payload.clone(), wizard.plan(), true, job.clone());
            wizard.stage = Stage::Installing(job);
            wizard.installing_page()
        } else {
            wizard.folder_page()
        };
        run(first, &mut wizard);
        match wizard.stage {
            Stage::Done => {
                if wizard.offer_launch && wizard.launch {
                    launch(&wizard.dir.join(EXE), wizard.machine);
                }
            }
            Stage::Failed => std::process::exit(1),
            _ => {}
        }
    }
}

#[cfg(windows)]
fn main() {
    setup::main();
}
