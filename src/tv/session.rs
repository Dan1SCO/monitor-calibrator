//! A TV session in the safe order of `library/tv/devmode-summary.md`: backup, plan, one Changes card, apply one at a
//! time with a read-back, then close everything that was opened. The only link this build can make is the dry run.

use super::{
    brands,
    config::{Brand, Config},
    link::{Access, DryRun, Link},
    writer::{KeyWriter, SharedLink, TvBackup, TvWriter},
};
use crate::{
    changes::{
        Applier, Card, ChangeLog, Class, Device, Plan, Proposal, Rules, Snapshot, Value, WriterSet,
    },
    data::Texts,
    naming::{DisplayDirs, Naming},
};
use anyhow::{Context, Result, bail};
use std::{cell::RefCell, path::Path, rc::Rc};

/// The rows of a card, as the lines a report prints.
fn card_lines(card: &Card, out: &mut Vec<String>) {
    for d in &card.devices {
        for k in &d.kinds {
            out.push(format!("   {}", k.title));
            for r in &k.rows {
                match &r.refused {
                    Some(why) => out.push(format!("     {}: not allowed ({why})", r.setting)),
                    None => out.push(format!("     {}: {} -> {}", r.setting, r.before, r.after)),
                }
            }
        }
    }
}

/// What a session opened or used, so the cleanup closes exactly that.
#[derive(Debug, Clone, Default)]
pub struct Flags {
    pub devmode_used: bool,
    pub app_installed: bool,
    pub adb_used: bool,
    pub calman_used: bool,
    pub patterns_used: bool,
}

impl Flags {
    pub fn is(&self, name: &str) -> bool {
        match name {
            "devmode_used" => self.devmode_used,
            "app_installed" => self.app_installed,
            "adb_used" => self.adb_used,
            "calman_used" => self.calman_used,
            "patterns_used" => self.patterns_used,
            _ => false,
        }
    }

    /// Everything a brand's cleanup can close (used by the dry run to show the whole list).
    pub fn all() -> Flags {
        Flags {
            devmode_used: true,
            app_installed: true,
            adb_used: true,
            calman_used: true,
            patterns_used: true,
        }
    }
}

/// One thing the cleanup closes.
#[derive(Debug, Clone)]
pub struct CleanupLine {
    pub id: String,
    pub machine: bool,
    /// The words (a text key), and how the person can tell it is off (a text key), for a guided step.
    pub text: String,
    pub check: Option<String>,
}

pub fn cleanup_lines(b: &Brand, f: &Flags) -> Vec<CleanupLine> {
    b.cleanup
        .iter()
        .filter(|c| c.only_if.as_deref().is_none_or(|n| f.is(n)))
        .map(|c| CleanupLine {
            id: c.id.clone(),
            machine: c.how == "machine",
            text: c.text.clone(),
            check: c.check.clone(),
        })
        .collect()
}

/// One row of the Changes card, in words.
#[derive(Debug, Clone, Default)]
pub struct CardLine {
    pub setting: String,
    pub before: String,
    pub after: String,
    pub refused: Option<String>,
}

/// What a session did, for a screen (the `lines` of the report are for the command line).
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub settings_read: usize,
    pub unreadable: usize,
    pub set_by_person: usize,
    pub input: String,
    pub mode: String,
    pub card: Vec<CardLine>,
    pub applied: usize,
    /// The change the TV did not keep, and why.
    pub stopped: Option<String>,
    pub put_back: usize,
}

pub struct DryReport {
    pub lines: Vec<String>,
    /// Every request the dry run recorded, secrets hidden.
    pub sent: Vec<String>,
    pub summary: Summary,
}

/// Run a whole session against the model of a TV: backup (saved and read back), plan, card, apply, verify, cleanup.
/// `changes` are (setting id, value text). `ignore` names settings whose writes the model TV ignores, to show the engine
/// stopping and offering the put-back. Files go under `work`.
pub fn dry_session(
    cfg: &Config,
    brand_id: &str,
    work: &Path,
    changes: &[(String, String)],
    ignore: &[String],
    put_back: bool,
    tools: bool,
) -> Result<DryReport> {
    let brand = cfg
        .brand
        .get(brand_id)
        .with_context(|| format!("no brand {brand_id}"))?
        .clone();
    let texts = Texts::load()?;
    let rules = Rules::load();
    let naming = Naming::load();
    let name = format!("Dry-run {}", brand.name);
    let dirs = DisplayDirs {
        root: work.join("Displays").join(naming.safe(&name)),
    };
    dirs.create()?;
    let device = Device {
        key: format!("dry-run:{brand_id}"),
        name: name.clone(),
    };
    let mut out = Vec::new();
    let mut tv = DryRun::new(brand.clone());
    for i in ignore {
        tv.ignore_writes.insert(i.clone());
    }
    let link: SharedLink = Rc::new(RefCell::new(Link::new(brand_id, cfg, Box::new(tv))?));
    let mut w = TvWriter::new(brand_id, cfg, link.clone())?;

    // 1. Backup.
    out.push(format!("1. Backup of {name} (nothing is changed yet)"));
    let backup = TvBackup::take(&mut w, "dry-run model", &rules);
    let saved = backup.save(&dirs, &naming)?;
    if cfg.session.verify_backup {
        backup.verify_file(&saved)?;
    }
    out.push(format!(
        "   shows input {} and picture mode {}; {} settings read, {} could not be, {} are set by the person; saved and read back: {}",
        backup.context.input,
        backup.context.mode,
        backup.settings.len(),
        backup.unreadable.len(),
        backup.set_by_person.len(),
        saved.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
    ));
    for (k, why) in &backup.unreadable {
        out.push(format!("   not read: {k}: {why}"));
    }
    let mut set = WriterSet::new()
        .with(w)
        .with(KeyWriter::new(cfg, link.clone()));
    let snap = Snapshot::take(&rules, "TV session", &device, &mut set);
    let snap_path = snap.save(&dirs, &naming)?;
    out.push(format!("   engine snapshot: {}", snap_path.display()));

    // 2. Plan.
    let mut proposals = Vec::new();
    for (id, text) in changes {
        let s = brand
            .setting(id)
            .with_context(|| format!("{id} is not a setting of {}", brand.name))?;
        let v = brands::value_of_text(s, text)?;
        let class = if id.starts_with("key.") {
            Class::KeyPress
        } else {
            Class::TvApi
        };
        proposals.push(Proposal::set(
            class,
            &format!("{brand_id}:{id}"),
            &s.label,
            v,
        ));
    }
    let plan = Plan::build(&rules, &mut set, "TV session", &device, proposals);
    let card = Card::of(&[&plan], &rules, &texts);
    out.push("2. The Changes card (confirmed once before anything is sent)".to_string());
    card_lines(&card, &mut out);
    if plan.is_empty() {
        out.push("   nothing to change".to_string());
    }

    // 3. Apply, one at a time, each read back.
    let mut log = ChangeLog::for_display(&dirs);
    let mut sum = Summary::default();
    if !plan.is_empty() {
        let mut ap = Applier::new(&mut log, &mut set, "dry-run", "TV session", &device)?;
        let res = ap.apply(plan.confirm(&card.confirmed())?);
        let mut applied = res.applied.clone();
        sum.applied = res.applied.len();
        sum.stopped = res
            .stopped
            .as_ref()
            .map(|s| format!("{}: {}", s.label, s.why));
        out.push(format!(
            "3. Applied {} change(s), each read back",
            res.applied.len()
        ));
        for s in &res.skipped {
            out.push(format!("   skipped: {s}"));
        }
        if let Some(s) = &res.stopped {
            out.push(format!(
                "   STOPPED at {}: {} -> the engine offers to put back what was done",
                s.label, s.why
            ));
            let mut all = res.applied.clone();
            all.push(s.entry);
            let back = ap.put_back(&all);
            sum.put_back = back.done.len();
            out.push(format!("   put back {} change(s)", back.done.len()));
            for (id, why) in &back.failed {
                out.push(format!("   could not put back #{id}: {why}"));
            }
            applied.clear();
        }
        if put_back && !applied.is_empty() {
            let back = ap.put_back(&applied);
            sum.put_back = back.done.len();
            out.push(format!(
                "4. Put back {} change(s), each read back ({} failed)",
                back.done.len(),
                back.failed.len()
            ));
        }
    }

    // The tools a session may open on the TV (the pattern generator, the pattern app): opened here the way a real run
    // would, so the cleanup below has something to close.
    if tools {
        let mut log = ChangeLog::for_display(&dirs);
        let proposals: Vec<Proposal> = brand
            .cleanup
            .iter()
            .filter(|c| c.how == "machine")
            .filter_map(|c| c.set.as_ref())
            .filter_map(|s| {
                let id = s.key.split_once(':').map_or(s.key.as_str(), |x| x.1);
                let label = brand.setting(id)?.label.clone();
                Some(Proposal::set(
                    Class::TvApi,
                    &s.key,
                    &label,
                    Value::Switch(true),
                ))
            })
            .collect();
        let plan = Plan::build(&rules, &mut set, "TV tools", &device, proposals);
        let tools_card = Card::of(&[&plan], &rules, &texts);
        out.push("   The Changes card for the tools (confirmed once)".to_string());
        card_lines(&tools_card, &mut out);
        let mut ap = Applier::new(&mut log, &mut set, "dry-run tools", "TV tools", &device)?;
        let res = ap.apply(plan.confirm(&tools_card.confirmed())?);
        out.push(format!(
            "4b. Opened {} tool(s) on the model TV, each read back",
            res.applied.len()
        ));
        if let Some(s) = res.stopped {
            out.push(format!("   STOPPED at {}: {}", s.label, s.why));
        }
        drop(ap);
        // The secrets of a session live in their own file. A made-up one stands in here, to show that a request with a
        // token is printed without it and that closing blanks the file and keeps it.
        let access_path = dirs.root.join("TV access.json");
        Access {
            ip: "0.0.0.0".into(),
            pin: Some("made-up-fingerprint".into()),
            client_key: Some("MADE-UP-CLIENT-KEY".into()),
            token: Some("MADE-UP-TOKEN".into()),
            psk: Some("MADE-UP-KEY".into()),
            closed_at: None,
        }
        .save(&access_path)?;
        out.push(format!(
            "   a request carrying a token is shown as: {}",
            super::link::redact(r#"{"AccessToken":"MADE-UP-TOKEN","contrast":30}"#)
        ));
        out.push("5a. Closing what was opened".to_string());
        run_cleanup(
            &brand,
            &rules,
            &texts,
            &mut set,
            &mut log,
            (&device, "dry-run cleanup"),
            &Flags::all(),
            Some(&access_path),
            &mut out,
        )?;
        let after = Access::load(&access_path);
        out.push(format!(
            "   access file kept: {}; secrets blanked: {}; closed at {}",
            access_path.is_file(),
            after.psk.is_none() && after.token.is_none() && after.client_key.is_none(),
            after.closed_at.unwrap_or_default()
        ));
    }

    // 5. Cleanup.
    out.push("5. Cleanup: what is closed at the end".to_string());
    for c in cleanup_lines(&brand, &Flags::all()) {
        out.push(format!(
            "   {} {}: {}",
            if c.machine { "the program" } else { "you" },
            c.id,
            texts.get(&c.text)
        ));
        if let Some(k) = &c.check {
            out.push(format!("     how to tell it is off: {}", texts.get(k)));
        }
    }
    let sent = link.borrow().sent.clone();
    if sent.iter().any(|s| s.contains("hidden")) {
        out.push("   (secrets in requests are hidden)".into());
    }
    // A dry run leaves no visit open: its sessions are marked complete, so the start-up check never offers them.
    let mut done = ChangeLog::for_display(&dirs);
    for s in ["dry-run", "dry-run tools", "dry-run cleanup"] {
        done.complete_session(s)?;
    }
    sum.settings_read = backup.settings.len();
    sum.unreadable = backup.unreadable.len();
    sum.set_by_person = backup.set_by_person.len();
    sum.input = backup.context.input.clone();
    sum.mode = backup.context.mode.clone();
    sum.card = card
        .devices
        .iter()
        .flat_map(|d| &d.kinds)
        .flat_map(|k| &k.rows)
        .map(|r| CardLine {
            setting: r.setting.clone(),
            before: r.before.clone(),
            after: r.after.clone(),
            refused: r.refused.clone(),
        })
        .collect();
    Ok(DryReport {
        lines: out,
        sent,
        summary: sum,
    })
}

/// What the program closes itself at the end of a session: the tools it opened (each a checked change, read back) and
/// the ADB link. Steps that only the person can do on the TV are listed by `cleanup_lines` and left to them.
#[allow(clippy::too_many_arguments)]
pub fn run_cleanup(
    brand: &Brand,
    rules: &Rules,
    texts: &Texts,
    set: &mut WriterSet,
    log: &mut ChangeLog,
    (device, session): (&Device, &str),
    flags: &Flags,
    access: Option<&Path>,
    out: &mut Vec<String>,
) -> Result<()> {
    if let Some(p) = access
        && p.is_file()
    {
        close_access(p)?;
        out.push("   access to the TV (key, token, pre-shared key): closed".to_string());
    }
    for c in brand
        .cleanup
        .iter()
        .filter(|c| c.how == "machine" && c.only_if.as_deref().is_none_or(|n| flags.is(n)))
    {
        if let Some(s) = &c.set {
            let id = s.key.split_once(':').map_or(s.key.as_str(), |x| x.1);
            let st = brand
                .setting(id)
                .with_context(|| format!("{id} is not a setting"))?;
            let want = brands::value_of_text(st, &s.value)?;
            let plan = Plan::build(
                rules,
                set,
                "TV cleanup",
                device,
                vec![Proposal::set(Class::TvApi, &s.key, &st.label, want)],
            );
            if plan.is_empty() {
                out.push(format!("   {}: already closed", st.label));
                continue;
            }
            // The cleanup's own card: what is closed, shown and confirmed like any other change.
            let card = Card::of(&[&plan], rules, texts);
            card_lines(&card, out);
            let mut ap = Applier::new(log, set, session, "TV cleanup", device)?;
            let res = ap.apply(plan.confirm(&card.confirmed())?);
            match res.stopped {
                Some(x) => out.push(format!("   {} was not closed: {}", x.label, x.why)),
                None => out.push(format!("   {}: closed and read back", st.label)),
            }
        }
        // Every close goes through a setting of the writer (the ADB link is one); a bare command is not allowed.
        if !c.adb.is_empty() {
            bail!(
                "the cleanup {} sends an ADB command directly; it must be a setting",
                c.id
            );
        }
    }
    Ok(())
}

/// Close access in the secrets file of a TV (marks it closed and blanks the secrets; the file stays).
pub fn close_access(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("there is no access file at {}", path.display());
    }
    let mut a = Access::load(path);
    a.close();
    a.save(path)
}

pub fn value_text(v: &Value) -> String {
    brands::text_of(v)
}
