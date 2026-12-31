//! Orion Dive without a window: lets this computer be controlled, and carries out requests from the command line.

// Without a console window when Windows starts it together with the desktop.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod guard;

use std::{io::{BufRead, Write}, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, bail};
use dive_brain::{Answer, Brain, Event, Flow, Settings};
use dive_proto::{Mode, Stand};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

const HELP: &str = "\
orion-dived on | off      lets your paired devices control this computer, now and after every start, or no longer
orion-dived pair          shows a code for a new device
orion-dived state         prints what the background program says about itself
orion-dived stop          ends the background program until the next start of the computer or of the window
orion-dived serve         the background program itself. It starts again after a breakdown, with --once it does not

orion-dived ask \"what to do\" [\"next request\" ...]   carry out requests on this computer
orion-dived look                                     print what the model would be told about the screen

Option for all of these:
  --data DIR       folder with keys, settings and paired devices

Options for ask:
  --model NAME     claude-opus-5-6 (default), claude-haiku-5-5
  --effort LEVEL   low (default), medium, high
  --limit USD      stop at this cost, 1.00 by default
  --mode MODE      look, careful, ask (default), auto or full: how much is done without a question
  --answer yes|no  answer every question the same way instead of asking here
  --json           one JSON object per line

For ask the key is read from ANTHROPIC_API_KEY.";

fn main() {
    #[cfg(windows)]
    // SAFETY: takes no pointers. Without a console to attach to it just fails.
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_default();
    let mut rest: Vec<String> = args.collect();
    let ended = if what == "serve" && rest.first().is_none_or(|a| a != "--once") { folder(&rest).and_then(|dir| guard::keep(&dir)) } else {
        if what == "serve" { rest.remove(0); }
        start(&what, rest).map(|()| 0)
    };
    std::process::exit(ended.unwrap_or_else(|e| { eprintln!("{e:#}"); 1 }));
}

#[tokio::main]
async fn start(what: &str, rest: Vec<String>) -> Result<()> {
    match what {
        "serve" => dive_core::serve(folder(&rest)?).await,
        "on" | "off" => {
            let on = what == "on";
            tell(folder(&rest)?, json!({ "do": "host", "on": on }), move |v| match v {
                Some(v) if v["on"] == "host" && v["active"] == on => { println!("{}", if on { "Your paired devices can control this computer." } else { "This computer can no longer be controlled." }); Some(Ok(())) }
                None => Some(if on { Err("the background program does not start") } else { println!("This computer can no longer be controlled."); Ok(()) }),
                _ => None,
            }).await
        }
        "pair" => {
            // A code that is still open from before is told first. It ends with this request.
            let (mut ended, mut shown) = (false, false);
            tell(folder(&rest)?, json!({ "do": "invite", "on": true }), move |v| {
                let Some(v) = v else { return Some(Err("the background program does not start")) };
                match (v["on"].as_str(), v["code"].as_str()) {
                    (Some("invite"), Some(code)) if code.len() == 8 && ended && !shown => { shown = true; println!("Type this code on the other device within two minutes: {}-{}", &code[..4], &code[4..]); None }
                    (Some("invite"), None) if shown => Some(Err("the code is over")),
                    (Some("invite"), None) => { ended = true; None }
                    (Some("paired"), _) => { println!("{} can now {} this computer.", v["device"]["name"].as_str().unwrap_or("The device"), if v["device"]["view_only"] == true { "watch" } else { "control" }); Some(Ok(())) }
                    _ => None,
                }
            }).await
        }
        "state" => tell(folder(&rest)?, json!({ "do": "nothing" }), |v| match v {
            Some(v) => { println!("{v}"); (v["on"] == "invite").then_some(Ok(())) }
            None => { println!("{}", json!({ "on": "host", "active": false })); Some(Ok(())) }
        }).await,
        "stop" => tell(folder(&rest)?, json!({ "do": "end" }), |v| v.is_none().then_some(Ok(()))).await,
        "ask" => ask(rest).await,
        "look" => { let m = dive_host::this_machine()?; println!("{}", dive_brain::describe_screen(m.as_ref())?); Ok(()) }
        _ => { println!("{HELP}"); Ok(()) }
    }
}

fn folder(args: &[String]) -> Result<PathBuf> {
    match args {
        [] => Ok(dive_core::data_dir()),
        [flag, dir] if flag == "--data" => Ok(dir.into()),
        _ => bail!("{HELP}"),
    }
}

/// Speaks with the background program until `news` has an end to report.
async fn tell(dir: PathBuf, command: Value, mut news: impl FnMut(Option<Value>) -> Option<Result<(), &'static str>>) -> Result<()> {
    let mut end = None;
    dive_core::tell_background(dir, command, |v| { end = news(v); end.is_none() }).await?;
    end.unwrap_or(Ok(())).map_err(anyhow::Error::msg)
}

async fn ask(args: Vec<String>) -> Result<()> {
    let mut settings = Settings {
        key: std::env::var("ANTHROPIC_API_KEY").context("ANTHROPIC_API_KEY is not set")?,
        model: "claude-opus-5-6".into(), effort: "low".into(), limit_usd: 1.0, base_url: std::env::var("ANTHROPIC_BASE_URL").ok(),
    };
    let (mut requests, mut json_lines, mut fixed, mut mode, mut dir) = (Vec::new(), false, None, Mode::default(), dive_core::data_dir());
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--model" => settings.model = value()?,
            "--effort" => settings.effort = value()?,
            "--limit" => settings.limit_usd = value()?.parse()?,
            "--answer" => fixed = Some(answer_of(&value()?)),
            "--mode" => mode = serde_json::from_value(json!(value()?)).context("the modes are look, careful, ask, auto and full")?,
            "--json" => json_lines = true,
            "--data" => dir = value()?.into(),
            _ if a.starts_with("--") => bail!("unknown option {a}"),
            _ => requests.push(a),
        }
    }
    if requests.is_empty() { bail!("{HELP}"); }
    let machine: Arc<dyn dive_host::Machine> = Arc::from(dive_host::this_machine()?);
    let (out, mut events) = mpsc::unbounded_channel();
    let (stop, flow) = watch::channel(Flow::Run);
    let mut brain = Brain::new(machine, settings, watch::channel(mode).1, out, flow, mpsc::unbounded_channel().1)?.remembering(dive_core::memory(dir)?, "");
    brain.warm_up().await?;
    tokio::spawn(async move { if tokio::signal::ctrl_c().await.is_ok() { let _ = stop.send(Flow::Stop); } std::future::pending::<()>().await });
    let printer = tokio::spawn(async move { while let Some(e) = events.recv().await { show(e, json_lines, fixed).await; } });
    let mut failed = false;
    for request in requests {
        match brain.ask(&request).await {
            Ok(r) => {
                let s = |d: Option<std::time::Duration>| d.map(|d| (d.as_secs_f64() * 100.0).round() / 100.0);
                println!("{}", json!({ "report": { "request": request, "answer": r.answer, "steps": r.steps, "actions": r.actions, "usd": (r.usd * 1e5).round() / 1e5,
                    "first_action_s": s(r.first_action), "first_word_s": s(r.first_word), "model_s": s(Some(r.model_time)), "checks": r.checks, "check_s": s(Some(r.check_time)), "total_s": s(Some(r.total)), "conversations": r.conversations } }));
            }
            Err(e) => { failed = true; println!("{}", json!({ "report": { "request": request, "trouble": e.what, "error": e.to_string() } })); }
        }
    }
    // The end of the last request is written after its answer.
    brain.finish().await;
    drop(brain);
    let _ = printer.await;
    if failed { std::process::exit(1); }
    Ok(())
}

fn answer_of(text: &str) -> Answer { Answer { yes: matches!(text, "y" | "yes" | "a" | "always"), session: matches!(text, "a" | "always"), ..Answer::default() } }

async fn show(e: Event, lines: bool, fixed: Option<Answer>) {
    let print = |v: serde_json::Value| if lines { println!("{v}") };
    match e {
        Event::Say(text, end) => if lines { print(json!({ "say": text, "end": end })) } else { print!("{text}{}", if end { "\n" } else { "" }); let _ = std::io::stdout().flush(); },
        Event::Did { deed, name, detail, ok, refused } => if lines { print(json!({ "did": deed, "name": name, "detail": detail, "ok": ok, "refused": refused })) } else { println!("  {} {deed:?} {name}", if ok { "-" } else if refused { "left out:" } else { "failed:" }) },
        Event::Mark(m) => print(json!({ "mark": m })),
        Event::Figure(f) => print(json!({ "figure": f })),
        Event::Phase(p) => print(json!({ "phase": p })),
        Event::Cost { task, total } => print(json!({ "cost": task, "total": total })),
        Event::Steers(sentence) => print(json!({ "steers": sentence })),
        Event::Taken(_) => {}
        Event::Memory { forgotten } => print(json!({ "memory": if forgotten { "forgotten" } else { "changed" } })),
        Event::Job(parts) => if lines { print(json!({ "job": parts })) } else { for p in parts.iter().filter(|p| p.state != Stand::Open) { println!("  [{}] {}", if p.state == Stand::Done { "x" } else { " " }, p.what); } },
        Event::Checked { step, judgement, waited } => print(json!({ "checked": step, "judged": judgement, "waited_ms": waited.as_millis() as u64 })),
        Event::Confirm { question: q, reply } => {
            print(json!({ "confirm": q }));
            let answer = match fixed {
                Some(a) => a,
                None => tokio::task::spawn_blocking(move || {
                    print!("{:?} {} {} {} [y/N{}] ", q.deed, q.name, q.detail, q.at, if q.session { "/always" } else { "" });
                    let _ = std::io::stdout().flush();
                    let mut line = String::new();
                    if std::io::stdin().lock().read_line(&mut line).is_ok() { answer_of(&line.trim().to_lowercase()) } else { Answer::default() }
                }).await.unwrap_or_default(),
            };
            let _ = reply.send(answer);
        }
    }
}
