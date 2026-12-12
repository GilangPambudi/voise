#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("Voise's uninstaller is for Windows.");
}

#[cfg(windows)]
fn main() {
    use std::path::Path;
    use voise_setup::gui::{CANCEL, Icon, Page, error, info, retry, show};
    use voise_setup::sys::{
        Access, check_writable, close_running, delete_user_data, desktop_link, init_com,
        registered_scopes, remove_autostart, remove_old_uninstallers, run_elevated, running_from,
        start_menu_link, system_dlls_only, temp_uninstaller, unregister_uninstaller,
    };
    use voise_setup::{APP, EXE, Options, UNINSTALLER, quote_arg};

    const REMOVE: i32 = 100;
    const TITLE: &str = "Voise Uninstall";

    system_dlls_only();
    let opts = Options::from_args();
    init_com();
    let Ok(me) = std::env::current_exe() else {
        std::process::exit(1)
    };

    let Some(dir) = opts.remove.clone() else {
        let Some(dir) = me.parent().map(Path::to_path_buf) else {
            std::process::exit(1)
        };
        let mut delete_data = opts.delete_data;
        if !opts.silent && !opts.yes {
            let running = if running_from(&dir).is_empty() {
                ""
            } else {
                "\n\nVoise is open: it is closed first."
            };
            let page = Page::new(
                Icon::App,
                format!("Remove {APP}?"),
                format!("This removes {APP} and its shortcuts from this computer.{running}"),
            )
            .titled(TITLE)
            .button(REMOVE, "Remove")
            .button(CANCEL, "Cancel")
            .checkbox("Also delete Voise settings", delete_data);
            let (button, ticked) = show(page);
            if button != REMOVE {
                return;
            }
            delete_data = ticked;
        }
        remove_old_uninstallers();
        let temp = temp_uninstaller();
        if let Err(e) = std::fs::copy(me.as_path(), temp.as_path()) {
            if !opts.silent {
                error(
                    TITLE,
                    &format!("{APP} wasn't removed"),
                    &format!("Couldn't start removing it: {e}"),
                );
            }
            std::process::exit(1);
        }
        let needs_admin = matches!(check_writable(&dir), Access::Denied);
        let started = if needs_admin {
            let mut args = format!("--remove {}", quote_arg(&dir.display().to_string()));
            if opts.silent {
                args.push_str(" /S");
            }
            if delete_data {
                args.push_str(" --delete-data");
            }
            run_elevated(&temp, &args, Some(&std::env::temp_dir()), false).map(|_| ())
        } else {
            let mut cmd = std::process::Command::new(&temp);
            cmd.arg("--remove")
                .arg(&dir)
                .current_dir(std::env::temp_dir());
            if opts.silent {
                cmd.arg("/S");
            }
            if delete_data {
                cmd.arg("--delete-data");
            }
            cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
        };
        if let Err(e) = &started
            && !opts.silent
        {
            error(
                TITLE,
                &format!("{APP} wasn't removed"),
                &format!("Couldn't start removing it: {e}"),
            );
        }
        std::process::exit(if started.is_ok() { 0 } else { 1 });
    };

    if !dir.join(UNINSTALLER).is_file() {
        std::process::exit(1);
    }
    close_running(&dir);
    let files: Vec<_> = [EXE, UNINSTALLER]
        .iter()
        .flat_map(|name| ["exe", "old", "new"].map(|ext| dir.join(name).with_extension(ext)))
        .collect();
    let mut removed = false;
    for attempt in 0..40 {
        if files
            .iter()
            .filter(|f| f.exists())
            .all(|f| std::fs::remove_file(f).is_ok())
        {
            removed = true;
            break;
        }
        if attempt < 20 || opts.silent {
            std::thread::sleep(std::time::Duration::from_millis(250));
        } else if !retry(
            TITLE,
            &format!("{APP} is still running"),
            "Close it (also from the tray icon), then choose Retry.",
        ) {
            break;
        }
    }
    if removed {
        let _ = std::fs::remove_dir(&dir);
        for machine in registered_scopes(&dir) {
            for link in [start_menu_link(machine), desktop_link(machine)]
                .into_iter()
                .flatten()
            {
                let _ = std::fs::remove_file(link);
            }
        }
        unregister_uninstaller(&dir);
        remove_autostart(&dir);
        if opts.delete_data {
            delete_user_data();
        }
        if !opts.silent {
            let kept = if opts.delete_data {
                "Your Voise settings were deleted too."
            } else {
                "Your Voise settings were kept, in case you install it again."
            };
            let folder = if dir.exists() {
                format!(
                    "\n\nThe folder {} holds other files and was left in place.",
                    dir.display()
                )
            } else {
                String::new()
            };
            info(TITLE, &format!("{APP} was removed"), &format!("{kept}{folder}"));
        }
    } else if !opts.silent {
        error(
            TITLE,
            &format!("{APP} wasn't removed"),
            &format!("Files in {} are still in use.", dir.display()),
        );
    }
    std::process::exit(if removed { 0 } else { 1 });
}
