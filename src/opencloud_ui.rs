//! Account UI shared by the welcome wizard and the editor's account menu.
use crate::opencloud_auth as auth;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex, OnceLock,
};
#[derive(Default)]
struct View {
    id: String,
    user: Option<auth::Identity>,
    note: String,
    config_job: Option<mpsc::Receiver<Result<String, &'static str>>>,
    config_status: String,
    want_project: bool,
    universe_id: String,
    project: Option<auth::Project>,
    project_job: Option<mpsc::Receiver<Result<auth::Project, &'static str>>>,
    job: Option<(
        Arc<AtomicBool>,
        mpsc::Receiver<Result<auth::Identity, &'static str>>,
    )>,
}
static VIEW: OnceLock<Mutex<View>> = OnceLock::new();
pub fn cancel() {
    if let Some(view) = VIEW.get().and_then(|v| v.lock().ok()) {
        if let Some((stop, _)) = &view.job {
            stop.store(true, Ordering::Release);
        }
    }
}
pub fn has_profile() -> bool {
    VIEW.get()
        .and_then(|v| v.lock().ok())
        .is_some_and(|v| v.user.is_some())
}
pub fn status_text() -> String {
    VIEW.get()
        .and_then(|v| v.lock().ok())
        .and_then(|v| {
            v.user.as_ref().map(|u| {
                format!(
                    "{} • Roblox account",
                    u.preferred_username
                        .as_deref()
                        .or(u.name.as_deref())
                        .unwrap_or(&u.sub)
                )
            })
        })
        .unwrap_or_else(|| "Local editing • sign in with Roblox for your profile".into())
}
pub fn show(ui: &mut egui::Ui) {
    let mut v = VIEW
        .get_or_init(|| {
            Mutex::new(View {
                id: std::env::var("RUSTUDIO_OAUTH_CLIENT_ID")
                    .ok()
                    .filter(|s| auth::valid_id(s))
                    .unwrap_or_default(),
                ..Default::default()
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((_, rx)) = &v.job {
        match rx.try_recv() {
            Ok(r) => {
                v.job = None;
                match r {
                    Ok(u) => {
                        v.user = Some(u);
                        v.note.clear()
                    }
                    Err(e) => v.note = e.to_string(),
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                v.job = None;
                v.note = "Sign-in stopped".into()
            }
            _ => {}
        }
    }
    if let Some(rx) = &v.project_job {
        match rx.try_recv() {
            Ok(result) => {
                v.project_job = None;
                match result {
                    Ok(p) => {
                        v.project = Some(p);
                        v.note.clear()
                    }
                    Err(e) => {
                        v.project = None;
                        v.note = e.into()
                    }
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                v.project_job = None;
                v.note = "Experience read stopped".into()
            }
            _ => {}
        }
    }
    if let Some(rx) = &v.config_job {
        match rx.try_recv() {
            Ok(result) => {
                v.config_job = None;
                v.config_status = result.unwrap_or_else(|e| e.into())
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                v.config_job = None;
                v.config_status = "Config read stopped".into()
            }
            _ => {}
        }
    }
    ui.heading("Roblox account");
    ui.label("Direct Roblox sign-in • Open Cloud");
    if let Some(who) = &v.user {
        ui.label(format!(
            "Signed in as {}",
            who.preferred_username
                .as_deref()
                .or(who.name.as_deref())
                .unwrap_or(&who.sub)
        ));
        let grant = who.project_grant();
        if let Some(g) = grant {
            ui.separator();
            ui.strong("Cloud experience");
            ui.small("Read metadata for an experience you allowed on Roblox.");
            ui.add(
                egui::TextEdit::singleline(&mut v.universe_id)
                    .hint_text("Universe ID")
                    .char_limit(20),
            );
            if ui
                .add_enabled(
                    g.active()
                        && v.config_job.is_none()
                        && v.project_job.is_none()
                        && auth::resource_id(&v.universe_id),
                    egui::Button::new("Load experience"),
                )
                .clicked()
            {
                let id = v.universe_id.clone();
                let (tx, rx) = mpsc::channel();
                v.project = None;
                v.note.clear();
                v.config_status.clear();
                let request = g.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(request.universe(&id));
                });
                v.project_job = Some(rx);
            }
            if v.project_job.is_some() {
                ui.spinner();
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150));
            }
            if let Some(p) = &v.project {
                ui.strong(p.display_name.as_deref().unwrap_or("Experience"));
                ui.label(&p.path);
                if let Some(owner) = p.group.as_ref().or(p.user.as_ref()) {
                    ui.label(format!("Owner: {owner}"));
                }
                if let Some(value) = &p.visibility {
                    ui.label(format!("Visibility: {value}"));
                }
                if let Some(value) = &p.update_time {
                    ui.label(format!("Updated: {value}"));
                }
                let confirmed = p.path.strip_prefix("universes/").unwrap_or("").to_string();
                if ui
                    .add_enabled(
                        g.active() && v.config_job.is_none(),
                        egui::Button::new("Read latest config revision"),
                    )
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(g.latest_config(&confirmed));
                    });
                    v.config_job = Some(rx);
                    v.config_status.clear();
                }
                if v.config_job.is_some() {
                    ui.spinner();
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(150));
                }
                if !v.config_status.is_empty() {
                    ui.small(&v.config_status);
                }
            }
        } else {
            ui.small("Profile-only grant. Sign in with read-only experience access to load project details.");
        }
        if ui.button("Sign out of this editor").clicked() {
            v.user = None;
            v.project_job = None;
            v.project = None;
            v.config_job = None;
            v.config_status.clear();
            v.universe_id.clear();
            v.note.clear()
        }
    } else if v.job.is_some() {
        ui.label("Confirm on Roblox in your browser.");
        if ui.button("Cancel").clicked() {
            if let Some((stop, _)) = &v.job {
                stop.store(true, Ordering::Release)
            }
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(150));
    } else {
        ui.label("Private OAuth app · public client ID (not a key)");
        ui.add(
            egui::TextEdit::singleline(&mut v.id)
                .hint_text("Creator Hub client ID")
                .char_limit(64),
        );
        ui.checkbox(&mut v.want_project, "Read experience details (optional)");
        if v.want_project {
            ui.small(
                "Adds universe:read for experience details and config revision history. Choose permitted experiences on Roblox. No write permission.",
            );
        }
        if ui
            .add_enabled(
                auth::valid_id(&v.id),
                egui::Button::new("Sign in with Roblox"),
            )
            .clicked()
        {
            match auth::begin(&v.id, v.want_project) {
                Err(e) => v.note = e.into(),
                Ok((p, url)) => {
                    let stop = Arc::new(AtomicBool::new(false));
                    let s = stop.clone();
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(auth::complete(p, &s));
                    });
                    v.job = Some((stop, rx));
                    v.note.clear();
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
        }
        ui.small(format!(
            "Registered development callback: {}",
            auth::REDIRECT
        ));
    }
    if !v.note.is_empty() {
        ui.label(&v.note);
    }
    ui.separator();
    ui.small("Local files and Play work without signing in. Project details are read-only. This is not a place download, Team Create session, or cloud save.");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_and_account_pane_render_without_any_credential_prompt() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(Default::default(), |ui| {
            show(ui);
        });
        fn collect(shape: &egui::Shape, text: &mut String) {
            match shape {
                egui::Shape::Text(t) => {
                    text.push_str(t.galley.text());
                    text.push('\n');
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect(s, text)
                    }
                }
                _ => {}
            }
        }
        let mut text = String::new();
        for c in &out.shapes {
            collect(&c.shape, &mut text)
        }
        assert!(text.contains("Direct Roblox sign-in"));
        assert!(text.contains("public client ID"));
        assert!(text.contains("Sign in with Roblox"));
        assert!(text.contains("Read experience details"));
        assert!(text.contains("Local files and Play work without signing in"));
        assert!(
            !text.contains("ROBLOSECURITY")
                && !text.contains("Password")
                && !text.contains("API key")
        );
        assert!(!has_profile());
        out.drop_without_applying_deltas();
    }
}
