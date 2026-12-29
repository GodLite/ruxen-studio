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
    want_snapshot: bool,
    place_id: String,
    snapshot_status: String,
    snapshot_job: Option<(
        auth::SnapshotTask,
        mpsc::Receiver<Result<String, &'static str>>,
    )>,
    universe_id: String,
    project: Option<auth::Project>,
    project_job: Option<mpsc::Receiver<Result<auth::Project, &'static str>>>,
    job: Option<AuthJob>,
}
enum AuthPurpose {
    Initial,
    Renew { subject: String },
}
struct AuthJob {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<auth::Identity, &'static str>>,
    purpose: AuthPurpose,
}
static VIEW: OnceLock<Mutex<View>> = OnceLock::new();
pub fn cancel() {
    if let Some(view) = VIEW.get().and_then(|v| v.lock().ok()) {
        if let Some((task, _)) = &view.snapshot_job {
            task.cancel();
        }
        if let Some(job) = &view.job {
            job.stop.store(true, Ordering::Release);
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
                let access = match u.project_grant().as_deref().map(auth::ProjectGrant::state) {
                    None => "Profile only",
                    Some(auth::GrantState::Active) => "Experience access active",
                    Some(auth::GrantState::Expired) => "Experience access expired",
                    Some(auth::GrantState::Rejected) => "Experience access rejected",
                };
                format!(
                    "{} • Roblox profile • {access}",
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
    render(ui, &mut v);
}
fn cloud_busy(v: &View) -> bool {
    v.job.is_some() || v.project_job.is_some() || v.config_job.is_some() || v.snapshot_job.is_some()
}
fn access_block(v: &View, g: &auth::ProjectGrant) -> Option<&'static str> {
    match g.state() {
        auth::GrantState::Expired => {
            return Some("Experience access expired. Your account profile is still signed in.")
        }
        auth::GrantState::Rejected => {
            return Some("Roblox no longer accepts this experience grant. Reauthorize to continue.")
        }
        auth::GrantState::Active => {}
    }
    if cloud_busy(v) {
        Some("Finish or cancel the current cloud request first.")
    } else {
        None
    }
}
fn load_block(v: &View, g: &auth::ProjectGrant) -> Option<&'static str> {
    access_block(v, g).or_else(|| {
        (!auth::resource_id(&v.universe_id)).then_some("Enter a valid numeric Universe ID.")
    })
}
fn project_block(v: &View, g: &auth::ProjectGrant, confirmed: &str) -> Option<&'static str> {
    access_block(v, g).or_else(|| {
        (confirmed != v.universe_id || !auth::resource_id(confirmed))
            .then_some("Load the entered experience before using its details.")
    })
}
fn start_auth(
    ui: &mut egui::Ui,
    v: &mut View,
    purpose: AuthPurpose,
    result: Result<(auth::Pending, String), &'static str>,
) {
    if cloud_busy(v) {
        return;
    }
    match result {
        Err(e) => v.note = e.into(),
        Ok((p, url)) => {
            let stop = Arc::new(AtomicBool::new(false));
            let worker = stop.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(auth::complete(p, &worker));
            });
            v.job = Some(AuthJob { stop, rx, purpose });
            v.note.clear();
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}
fn poll_auth(v: &mut View) {
    let Some(job) = &v.job else {
        return;
    };
    let result = match job.rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Disconnected) => Err("Sign-in stopped"),
        Err(mpsc::TryRecvError::Empty) => return,
    };
    let job = v.job.take().unwrap();
    // Cancellation after a worker returned but before the pane accepted it
    // must not install a new grant. No worker may replace the cached identity.
    if job.stop.load(Ordering::Acquire) {
        v.note = match job.purpose {
            AuthPurpose::Initial => "Sign-in cancelled",
            AuthPurpose::Renew { .. } => {
                "Reauthorization cancelled; your account and inputs are unchanged"
            }
        }
        .into();
        return;
    }
    let user = match result {
        Ok(user) => user,
        Err(e) => {
            v.note = e.into();
            return;
        }
    };
    match job.purpose {
        AuthPurpose::Initial => {
            v.user = Some(user);
            v.note.clear();
        }
        AuthPurpose::Renew { subject } => {
            if v.user.as_ref().is_none_or(|u| u.sub != subject) || user.sub != subject {
                v.note =
                    "Reauthorization returned another Roblox account; sign out to switch accounts"
                        .into();
                return;
            }
            let Some(new_grant) = user.project_grant().filter(|g| g.active()) else {
                v.note =
                    "Roblox did not renew experience access; your profile and inputs are unchanged"
                        .into();
                return;
            };
            if let Some(old) = v.user.as_ref().and_then(auth::Identity::project_grant) {
                old.invalidate();
            }
            // Resource selection may differ after explicit Roblox consent.
            // Keep the user's IDs, but never trust a prior loaded project for
            // a new bearer: require an explicit Load with the renewed grant.
            v.project = None;
            v.config_status.clear();
            v.snapshot_status.clear();
            v.user = Some(user);
            v.note = if new_grant.snapshot_permission() {
                "Experience access renewed. Load the experience again."
            } else {
                "Read-only experience access renewed. Load the experience again."
            }
            .into();
        }
    }
}
fn show_auth_job(ui: &mut egui::Ui, v: &View) {
    if let Some(job) = &v.job {
        ui.label(match &job.purpose {
            AuthPurpose::Initial => "Confirm on Roblox in your browser.",
            AuthPurpose::Renew { .. } => "Confirm reauthorization on Roblox in your browser.",
        });
        ui.spinner();
        if ui.button("Cancel authorization").clicked() {
            job.stop.store(true, Ordering::Release);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(150));
    }
}
fn sign_out(v: &mut View) {
    if let Some(job) = v.job.take() {
        job.stop.store(true, Ordering::Release);
    }
    if let Some((task, _)) = v.snapshot_job.take() {
        task.cancel();
    }
    if let Some(g) = v.user.as_ref().and_then(auth::Identity::project_grant) {
        g.invalidate();
    }
    v.snapshot_status.clear();
    v.place_id.clear();
    v.want_project = false;
    v.want_snapshot = false;
    v.user = None;
    v.project_job = None;
    v.project = None;
    v.config_job = None;
    v.config_status.clear();
    v.universe_id.clear();
    v.note.clear();
}
fn render(ui: &mut egui::Ui, v: &mut View) {
    poll_auth(v);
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
    if let Some((_, rx)) = &v.snapshot_job {
        match rx.try_recv() {
            Ok(result) => {
                v.snapshot_job = None;
                v.snapshot_status = result.unwrap_or_else(|e| e.into());
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                v.snapshot_job = None;
                v.snapshot_status = "Snapshot request stopped".into();
            }
            Err(mpsc::TryRecvError::Empty) => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
    }
    ui.heading("Roblox account");
    ui.label("Direct Roblox sign-in • Open Cloud");
    ui.small("Ruxen Studio is independent; continue through official Roblox consent.");
    if let Some(who) = &v.user {
        ui.label(format!(
            "Signed in as {}",
            who.preferred_username
                .as_deref()
                .or(who.name.as_deref())
                .unwrap_or(&who.sub)
        ));
        let grant = who.project_grant();
        let subject = who.sub.clone();
        ui.small("Your account profile and temporary experience access are separate.");
        if let Some(g) = grant {
            ui.separator();
            ui.strong("Cloud experience");
            if let Some(remaining) = g.remaining() {
                // One expiry wake, no continuously animated idle countdown.
                ui.ctx().request_repaint_after(remaining);
                ui.small("Experience access active • read-only Open Cloud");
            } else {
                ui.label(access_block(v, &g).unwrap_or("Experience access needs reauthorization."));
                ui.small(format!(
                    "Reauthorize only the previously granted permissions: {}",
                    g.renewal_scope()
                ));
                if ui
                    .add_enabled(
                        !cloud_busy(v),
                        egui::Button::new("Reauthorize experience access"),
                    )
                    .on_disabled_hover_text("Finish or cancel the current cloud request first.")
                    .clicked()
                {
                    let result = who.begin_reauthorize();
                    start_auth(ui, v, AuthPurpose::Renew { subject }, result);
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut v.universe_id)
                    .hint_text("Universe ID")
                    .char_limit(20),
            );
            let blocked = load_block(v, &g);
            if ui
                .add_enabled(blocked.is_none(), egui::Button::new("Load experience"))
                .on_disabled_hover_text(blocked.unwrap_or_default())
                .clicked()
            {
                let id = v.universe_id.clone();
                let (tx, rx) = mpsc::channel();
                v.project = None;
                v.note.clear();
                v.config_status.clear();
                // The user may be reloading after a renewal. Keep the typed
                // place ID; the existing scoped Place response checks ownership.
                v.snapshot_status.clear();
                let request = g.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(request.universe(&id));
                });
                v.project_job = Some(rx);
            }
            if let Some(reason) = blocked {
                ui.small(reason);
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
                let blocked = project_block(v, &g, &confirmed);
                if let Some(reason) = blocked {
                    ui.small(reason);
                }
                if g.snapshot_permission() {
                    ui.separator();
                    ui.strong("Published place snapshot");
                    ui.small("Saves a new local .rbxl file. Does not open scripts, download Team Create drafts, or publish.");
                    ui.add(
                        egui::TextEdit::singleline(&mut v.place_id)
                            .hint_text("Place ID in this experience")
                            .char_limit(20),
                    );
                    let snapshot_block = blocked.or_else(|| {
                        (!auth::resource_id(&v.place_id))
                            .then_some("Enter a valid numeric Place ID.")
                    });
                    if ui
                        .add_enabled(
                            snapshot_block.is_none() && g.can_snapshot(),
                            egui::Button::new("Choose folder and download a copy"),
                        )
                        .on_disabled_hover_text(
                            snapshot_block.unwrap_or("Snapshot access expired; reauthorize."),
                        )
                        .clicked()
                    {
                        if let Some(dir) = crate::choose_snapshot_folder() {
                            let g = g.clone();
                            let u = confirmed.clone();
                            let p = v.place_id.clone();
                            let task = auth::SnapshotTask::default();
                            let worker = task.clone();
                            let (tx, rx) = mpsc::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(g.save_snapshot(&u, &p, &dir, &worker));
                            });
                            v.snapshot_job = Some((task, rx));
                            v.snapshot_status.clear();
                        }
                    }
                    if let Some(reason) = snapshot_block {
                        ui.small(reason);
                    }
                    if let Some((task, _)) = &v.snapshot_job {
                        ui.spinner();
                        if ui.button("Cancel download").clicked() {
                            task.cancel();
                        }
                    }
                    if !v.snapshot_status.is_empty() {
                        ui.small(&v.snapshot_status);
                    }
                } else {
                    ui.small("Snapshot permission was not granted. Published-place copies require separate asset permission; it is not added by renewal.");
                }
                if ui
                    .add_enabled(
                        blocked.is_none() && !cloud_busy(v),
                        egui::Button::new("Read latest config revision"),
                    )
                    .on_disabled_hover_text(
                        blocked.unwrap_or("Finish the current cloud request first."),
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
            ui.separator();
            ui.small("Profile-only grant. Sign out of this editor first, then select optional Read experience details if you want to authorize it.");
        }
        show_auth_job(ui, v);
        if ui.button("Sign out of this editor").clicked() {
            sign_out(v);
        }
    } else if v.job.is_some() {
        show_auth_job(ui, v);
    } else {
        ui.label("Private OAuth app · public client ID (not a key)");
        ui.add(
            egui::TextEdit::singleline(&mut v.id)
                .hint_text("Creator Hub client ID")
                .char_limit(64),
        );
        ui.checkbox(&mut v.want_project, "Read experience details (optional)");
        if v.want_project {
            ui.checkbox(
                &mut v.want_snapshot,
                "Also allow published-place snapshots (optional)",
            );
            if v.want_snapshot {
                ui.small("Adds Roblox's broader legacy-asset:manage permission. This editor uses it only to GET a place belonging to the selected experience. Leave off for metadata only.");
            }
            ui.small(
                "Adds universe:read for experience details and config revision history. Choose permitted experiences on Roblox. No publish operation.",
            );
        }
        if !v.want_project {
            v.want_snapshot = false;
        }
        if ui
            .add_enabled(
                auth::valid_id(&v.id),
                egui::Button::new("Sign in with Roblox"),
            )
            .clicked()
        {
            let result = auth::begin(&v.id, v.want_project, v.want_project && v.want_snapshot);
            start_auth(ui, v, AuthPurpose::Initial, result);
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
    ui.small("Local files and Play work without signing in. Snapshots are optional published copies, not Team Create sessions or cloud saves.");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paint(view: &mut View) -> String {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(Default::default(), |ui| render(ui, view));
        fn text(s: &egui::Shape, b: &mut String) {
            match s {
                egui::Shape::Text(t) => {
                    b.push_str(t.galley.text());
                    b.push('\n')
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        text(s, b)
                    }
                }
                _ => {}
            }
        }
        let mut labels = String::new();
        for shape in &out.shapes {
            text(&shape.shape, &mut labels);
        }
        out.drop_without_applying_deltas();
        labels
    }
    #[test]
    fn snapshot_controls_follow_separate_grant_in_the_real_account_pane() {
        let mut v = View::default();
        assert!(!paint(&mut v).contains("legacy-asset:manage"));
        v.want_project = true;
        v.want_snapshot = true;
        assert!(paint(&mut v).contains("legacy-asset:manage"));
        v.universe_id = "12".into();
        v.place_id = "34".into();
        v.project = Some(auth::Project {
            path: "universes/12".into(),
            display_name: Some("Fixture".into()),
            update_time: None,
            group: None,
            user: None,
            visibility: None,
        });
        v.user = Some(auth::test_identity(false));
        assert!(!paint(&mut v).contains("Choose folder and download a copy"));
        v.user = Some(auth::test_identity(true));
        assert!(paint(&mut v).contains("Choose folder and download a copy"));
    }
    fn expired_view() -> View {
        View {
            user: Some(auth::test_identity_with_deadline(
                true,
                std::time::Instant::now(),
            )),
            universe_id: "12".into(),
            place_id: "34".into(),
            project: Some(auth::Project {
                path: "universes/12".into(),
                display_name: Some("Fixture".into()),
                update_time: None,
                group: None,
                user: None,
                visibility: None,
            }),
            config_status: "old config".into(),
            snapshot_status: "old snapshot".into(),
            ..Default::default()
        }
    }
    fn send_renewal(v: &mut View, result: Result<auth::Identity, &'static str>, cancel: bool) {
        let stop = Arc::new(AtomicBool::new(cancel));
        let (tx, rx) = mpsc::channel();
        assert!(tx.send(result).is_ok());
        v.job = Some(AuthJob {
            stop,
            rx,
            purpose: AuthPurpose::Renew {
                subject: "fixture".into(),
            },
        });
    }
    fn assert_expired_inputs(v: &View) {
        assert_eq!(v.user.as_ref().unwrap().sub, "fixture");
        assert_eq!(
            v.user.as_ref().unwrap().project_grant().unwrap().state(),
            auth::GrantState::Expired
        );
        assert_eq!(v.universe_id, "12");
        assert_eq!(v.place_id, "34");
        assert_eq!(v.project.as_ref().unwrap().path, "universes/12");
    }
    #[test]
    fn expired_and_rejected_grants_have_visible_reason_and_explicit_renewal() {
        let mut v = expired_view();
        let labels = paint(&mut v);
        assert!(
            labels.contains("Signed in as fixture")
                && labels.contains("Experience access expired")
                && labels.contains("Reauthorize experience access")
                && labels.contains("legacy-asset:manage")
        );
        assert!(v.job.is_none()); // Painting must never open the browser or start a request.
        assert_expired_inputs(&v);
        let g = v.user.as_ref().unwrap().project_grant().unwrap();
        assert!(load_block(&v, &g).unwrap().contains("expired"));
        assert!(project_block(&v, &g, "12").is_some());
        g.invalidate();
        let rejected = paint(&mut v);
        assert!(
            rejected.contains("Roblox no longer accepts")
                && rejected.contains("Reauthorize experience access")
        );
        assert!(v.job.is_none() && load_block(&v, &g).is_some());
    }
    #[test]
    fn cancelled_denied_wrong_account_and_missing_grant_keep_profile_and_inputs() {
        let mut other = auth::test_identity(true);
        other.sub = "other".into();
        let no_grant: auth::Identity = serde_json::from_str(r#"{"sub":"fixture"}"#).unwrap();
        for (result, cancelled, reason) in [
            (Ok(auth::test_identity(true)), true, "cancelled"),
            (Err("Authorization declined"), false, "declined"),
            (Ok(other), false, "another Roblox account"),
            (Ok(no_grant), false, "did not renew experience access"),
        ] {
            let mut v = expired_view();
            send_renewal(&mut v, result, cancelled);
            let labels = paint(&mut v);
            assert!(labels.contains(reason), "{labels}");
            assert_expired_inputs(&v);
            assert!(v.job.is_none());
        }
    }
    #[test]
    fn same_account_renewal_keeps_ids_but_requires_fresh_project_read() {
        let mut v = expired_view();
        let old = v.user.as_ref().unwrap().project_grant().unwrap();
        send_renewal(&mut v, Ok(auth::test_identity(false)), false);
        let labels = paint(&mut v);
        let new = v.user.as_ref().unwrap().project_grant().unwrap();
        assert!(
            labels.contains("Read-only experience access renewed")
                && labels.contains("Load experience")
        );
        assert!(!labels.contains("Choose folder and download a copy"));
        assert_eq!(old.state(), auth::GrantState::Rejected);
        assert!(new.active() && !new.can_snapshot() && v.project.is_none());
        assert_eq!(v.universe_id, "12");
        assert_eq!(v.place_id, "34");
        assert!(
            v.config_status.is_empty()
                && v.snapshot_status.is_empty()
                && load_block(&v, &new).is_none()
        );
        v.universe_id.clear();
        assert!(load_block(&v, &new)
            .unwrap()
            .contains("numeric Universe ID"));
        v.universe_id = "12".into();
        assert!(project_block(&v, &new, "99").is_some());
    }
    #[test]
    fn signout_cancels_pending_renewal_and_cannot_accept_late_response() {
        let mut v = expired_view();
        let old = v.user.as_ref().unwrap().project_grant().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        v.job = Some(AuthJob {
            stop: stop.clone(),
            rx,
            purpose: AuthPurpose::Renew {
                subject: "fixture".into(),
            },
        });
        assert!(paint(&mut v).contains("Confirm reauthorization on Roblox"));
        sign_out(&mut v);
        assert!(stop.load(Ordering::Acquire) && v.user.is_none() && v.job.is_none());
        assert_eq!(old.state(), auth::GrantState::Rejected);
        assert!(tx.send(Ok(auth::test_identity(true))).is_err());
    }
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
        assert!(text.contains("Ruxen Studio is independent"));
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
