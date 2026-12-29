#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use studio_core::terminal::Terminals;
use studio_core::{agent, chats, compare, connect, custom, formulas, glue, project, scm, versions, ChatRequest, Core};
use tauri::{Emitter, Manager, State};

/// WebKitGTK's GPU paths draw black tiles and dark patches over areas that
/// repaint (scrolling lists, the terminal) under WSLg and on some Linux GPU
/// drivers. Turn them off before the webview starts, unless the user set
/// these variables themselves.
#[cfg(target_os = "linux")]
fn webkit_render_workarounds() {
    let set_default = |key: &str, value: &str| {
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
        }
    };
    set_default("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    if studio_core::discover::in_wsl() {
        set_default("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
}

fn main() {
    if studio_core::reads_a_pdf() {
        return;
    }
    // Both must run before any other thread starts and before the webview loads.
    #[cfg(unix)]
    studio_core::links::widen_path();
    #[cfg(target_os = "linux")]
    webkit_render_workarounds();
    let context = tauri::generate_context!();
    studio_core::moved::from_the_first_name(&context.config().identifier);

    // The bridge hub runs inside the app, on 127.0.0.1 only: tool add-ons
    // (Blender, FreeCAD, ...) connect to it while Taricha is open.
    let port = std::env::var("BRIDGE_HUB_PORT").ok().and_then(|p| p.parse::<u16>().ok()).unwrap_or(8765);
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{port}"));
    let core = Core::with_hub(hub.handle());

    let builder = tauri::Builder::default();
    // Two of them would fight over the same windows: opening it again brings
    // the one that is there to the front.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
    let result = builder
        .manage(core)
        .manage(ActiveStreams::default())
        .manage(Terminals::default())
        .manage(Finder::default())
        .invoke_handler(tauri::generate_handler![
            set_settings,
            chat_stream,
            chat_cancel,
            warm_model,
            agent_rules,
            agent_now,
            agent_warm,
            agent_easy,
            agent_read,
            agent_allow,
            agent_drop,
            quicker_model,
            update_check,
            update_page,
            chat_list,
            chat_read,
            chat_save,
            chat_delete,
            read_pdf_text,
            scm_status,
            scm_diff,
            scm_stage,
            scm_unstage,
            scm_discard,
            scm_commit,
            scm_init,
            scm_compare,
            scm_skip_backups,
            scm_log,
            custom_list,
            custom_read,
            custom_create,
            custom_add_plugin,
            custom_remove,
            term_open,
            term_write,
            term_resize,
            term_close,
            get_tools,
            set_display_mode,
            connect_tool,
            disconnect_tool,
            hub_status,
            scan_tools,
            get_activity_log,
            clear_activity_log,
            list_dir,
            home_dir,
            places,
            file_starters,
            file_new,
            folder_new,
            project_new,
            files_add,
            file_copy,
            file_rename,
            file_trash,
            file_untrash,
            file_move,
            file_move_into,
            text_open,
            text_save,
            text_stamps,
            file_timeline,
            version_text,
            version_restore,
            version_compare,
            version_copy,
            replace_places,
            replace_do,
            file_reveal,
            path_text,
            path_here,
            project_zip,
            file_search,
            file_search_more,
            file_search_stop,
            scan_local_models,
            list_models,
            key_status,
            forget_key,
            file_info,
            run_file,
            stop_run,
            open_file,
            open_tool,
            view_tool,
            shot_tool,
            place_tools,
            windows_supported,
            warm_screens,
            focus_tool,
            outside_windows,
            tool_icon,
            conn_list,
            conn_targets,
            conn_ways,
            conn_check,
            conn_save,
            conn_delete,
            conn_start,
            conn_stop,
            conn_stop_all,
            conn_control,
            conn_size_find,
            conn_size_set,
            conn_show,
            conn_open_file,
            conn_example,
            conn_motion,
            formulas_uses,
            packs,
            pack_lines,
            formulas_load,
            formulas_work,
            formulas_take,
            formulas_write,
            formulas_send,
            formulas_example,
            formulas_read,
            formulas_own,
            formulas_give,
            formulas_test,
            materials,
            material_text,
            part_measure,
            part_material,
            table_read,
        ])
        .on_window_event(|window, event| {
            // Closing the window ends every shell the terminal panel started.
            if let tauri::WindowEvent::Destroyed = event {
                window.state::<Terminals>().close_all();
                // ... and the file being run. Its thread needs a moment to end it.
                let core = window.state::<Core>();
                core.close_screens();
                core.stop_run();
                core.connections.stop_all();
                for _ in 0..40 {
                    if !core.is_running() && !core.connections.busy() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
        })
        .setup(move |app| {
            let window = app.get_webview_window("main").unwrap();
            // A small screen, or one with large text, is lower than the window.
            if let (Ok(Some(screen)), Ok(size)) = (window.current_monitor(), window.outer_size()) {
                let room = screen.work_area().size;
                if size.width > room.width || size.height > room.height {
                    // This size when it is no longer maximized.
                    let _ = window.set_size(tauri::PhysicalSize::new(room.width * 9 / 10, room.height * 9 / 10));
                    let _ = window.center();
                    let _ = window.maximize();
                }
            }
            window.show().unwrap();
            std::thread::spawn(studio_core::versions::clear_old);
            // An app shown inside was closed, minimized, maximized...
            let page = app.handle().clone();
            app.state::<Core>().on_screens_change(move |dropped| {
                let _ = match dropped {
                    Some(window) => page.emit("window-dropped", window), // on the workspace: ask
                    None => page.emit("screens-changed", ()),
                };
            });
            // A connection started, sent something, failed...
            let page = app.handle().clone();
            app.state::<Core>().connections.on_change(move || {
                let _ = page.emit("connections-changed", ());
            });
            // Hub events update the workspace, then reach the UI. One after the
            // other: when an app's first window closes and its second takes over,
            // "closed" and "linked" come at the same moment and must not swap.
            let handle = app.handle().clone();
            let (tell, mut events) = tokio::sync::mpsc::unbounded_channel();
            hub.handle().on_event(move |event| {
                let _ = tell.send(event);
            });
            tauri::async_runtime::spawn(async move {
                while let Some(event) = events.recv().await {
                    if let Some(name) = handle.state::<Core>().on_hub_event(&event).await {
                        let _ = handle.emit(name, ());
                    }
                }
            });
            tauri::async_runtime::spawn(async move {
                if let Err(e) = hub.run().await {
                    eprintln!("bridge hub: {e:#}");
                }
            });
            Ok(())
        })
        .run(context);

    result.expect("error while running tauri application");
}

/// An error with its causes, for the page.
fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Run work on files or programs off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?.map_err(text)
}

/// Returns where the key ended up: "keychain", "session" (memory only) or "none".
#[tauri::command(rename_all = "snake_case")]
async fn set_settings(
    settings: studio_core::Settings,
    core: State<'_, Core>,
) -> Result<studio_core::KeyStore, String> {
    core.set_settings(settings).await.map_err(text)
}

/// Model servers running on this computer and the models each one offers.
#[tauri::command(rename_all = "snake_case")]
async fn scan_local_models(core: State<'_, Core>) -> Result<studio_core::ScanResult, String> {
    Ok(core.scan_local_models().await)
}

/// Models a provider offers. An empty api_key uses the provider's saved key.
#[tauri::command(rename_all = "snake_case")]
async fn list_models(
    provider: String,
    base_url: String,
    api_key: String,
    core: State<'_, Core>,
) -> Result<Vec<String>, String> {
    core.list_models(&provider, &base_url, &api_key).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn key_status(provider: String, core: State<'_, Core>) -> Result<studio_core::KeyStore, String> {
    Ok(core.key_status(&provider).await)
}

#[tauri::command(rename_all = "snake_case")]
async fn forget_key(provider: String, core: State<'_, Core>) -> Result<(), String> {
    core.forget_key(&provider).await.map_err(text)
}


type Streams = std::collections::HashMap<String, tauri::async_runtime::JoinHandle<()>>;

/// The answers being written, by turn id. Several sessions can answer at once.
#[derive(Default)]
struct ActiveStreams(std::sync::Mutex<Streams>);

impl ActiveStreams {
    fn lock(&self) -> std::sync::MutexGuard<'_, Streams> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A piece of an answer, for the turn that asked.
#[derive(Clone, Serialize)]
struct StreamPayload {
    turn: String,
    message: String,
}

/// How long to wait for the first piece of a reply (a cold model may still be
/// loading), and then between pieces.
const FIRST_CHUNK_WAIT: std::time::Duration = std::time::Duration::from_secs(180);
const NEXT_CHUNK_WAIT: std::time::Duration = std::time::Duration::from_secs(90);

/// Start an answer. Everything about it, errors included, arrives as events
/// carrying `turn`.
#[tauri::command(rename_all = "snake_case")]
async fn chat_stream(turn: String, req: ChatRequest, active: State<'_, ActiveStreams>, app_handle: tauri::AppHandle) -> Result<(), String> {
    // Holding the lock until the handle is stored keeps a very quick answer
    // from removing its entry before it exists.
    let mut running = active.lock();
    let id = turn.clone();
    let task = tauri::async_runtime::spawn(async move {
        let emit = |name: &str, message: String| {
            let _ = app_handle.emit(name, StreamPayload { turn: turn.clone(), message });
        };
        let others = || app_handle.state::<ActiveStreams>().lock().len() > 1;
        if let Err(message) = pass_on(&app_handle.state::<Core>(), req, &others, &emit).await {
            emit("stream-error", message);
        }
        emit("stream-done", String::new());
        app_handle.state::<ActiveStreams>().lock().remove(&turn);
    });
    running.insert(id, task);
    Ok(())
}

/// Wait for the start of a reply. A local server often answers one session at a
/// time, so while `others` are answering this one may be queued: wait longer.
async fn first<T>(reply: impl std::future::Future<Output = T>, others: &impl Fn() -> bool) -> Result<T, String> {
    let mut reply = std::pin::pin!(reply);
    let mut waits = 0;
    loop {
        if let Ok(got) = tokio::time::timeout(FIRST_CHUNK_WAIT, &mut reply).await {
            return Ok(got);
        }
        waits += 1;
        if waits == 5 || !others() {
            let minutes = waits * FIRST_CHUNK_WAIT.as_secs() / 60;
            return Err(format!("no reply within {minutes} minutes. The model may be too large for this computer"));
        }
    }
}

/// Send each piece of the answer to the UI until it ends.
async fn pass_on(core: &Core, req: ChatRequest, others: &(impl Fn() -> bool + Sync), emit: &(impl Fn(&str, String) + Sync)) -> Result<(), String> {
    use futures_util::stream::StreamExt;
    let mut stream = first(core.stream(req), others).await?.map_err(|e| e.to_string())?;
    let mut got_any = false;
    loop {
        let next = if got_any {
            tokio::time::timeout(NEXT_CHUNK_WAIT, stream.next())
                .await
                .map_err(|_| format!("the model stopped sending for {} seconds", NEXT_CHUNK_WAIT.as_secs()))?
        } else {
            first(stream.next(), others).await?
        };
        let Some(chunk) = next else { return Ok(()) };
        let chunk = chunk.map_err(|e| e.to_string())?;
        got_any = true;
        // Thinking models reason first; the UI shows it in a collapsed block.
        if !chunk.reasoning.is_empty() {
            emit("stream-thinking", chunk.reasoning);
        }
        if !chunk.content.is_empty() {
            emit("stream-chunk", chunk.content);
        }
    }
}

/*── Saved AI sessions (files in the user's own folder) ──*/

#[tauri::command(rename_all = "snake_case")]
async fn chat_list() -> Result<Vec<chats::ChatInfo>, String> {
    blocking(chats::list).await
}

#[tauri::command(rename_all = "snake_case")]
async fn chat_read(id: String) -> Result<chats::Chat, String> {
    blocking(move || chats::read(&id)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn chat_save(chat: chats::Chat) -> Result<(), String> {
    blocking(move || chats::save(&chat)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn chat_delete(id: String) -> Result<(), String> {
    blocking(move || chats::delete(&id)).await
}

/*── AI customizations: skills, instructions, prompts and modes (text only) ──*/

#[tauri::command(rename_all = "snake_case")]
async fn custom_list(project: Option<String>, refresh: Option<bool>) -> Result<custom::Found, String> {
    blocking(move || Ok(custom::discover_cached(project.as_deref(), refresh.unwrap_or(false)))).await
}

#[tauri::command(rename_all = "snake_case")]
async fn custom_read(project: Option<String>, id: String) -> Result<String, String> {
    blocking(move || custom::read(project.as_deref(), &id)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn custom_create(kind: custom::Kind, name: String, description: String, body: String) -> Result<custom::Item, String> {
    blocking(move || custom::create(kind, &name, &description, &body)).await
}

#[derive(Serialize)]
struct PluginAdded {
    name: String,
    files: usize,
}

#[tauri::command(rename_all = "snake_case")]
async fn custom_add_plugin(folder: String) -> Result<PluginAdded, String> {
    blocking(move || custom::add_plugin(&folder).map(|(name, files)| PluginAdded { name, files })).await
}

#[tauri::command(rename_all = "snake_case")]
async fn custom_remove(id: String) -> Result<(), String> {
    blocking(move || custom::remove(&id)).await
}

/*── Terminal panel: the user's shell in a pseudo-terminal ──*/

#[derive(Clone, Serialize)]
struct TermOutput {
    id: u32,
    /// Output bytes as base64; empty when the shell has ended.
    data: String,
}

#[derive(Serialize)]
struct TermOpened {
    id: u32,
    shell: String,
}

#[tauri::command(rename_all = "snake_case")]
async fn term_open(
    app: tauri::AppHandle,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
) -> Result<TermOpened, String> {
    use base64::Engine;
    let page = app.clone();
    let emit = move |id: u32, bytes: &[u8]| {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        let _ = page.emit("term-output", TermOutput { id, data });
    };
    blocking(move || app.state::<Terminals>().open(cwd.as_deref(), cols, rows, emit).map(|(id, shell)| TermOpened { id, shell })).await
}

/// Not async: these run one after the other, so quick keys keep their order.
#[tauri::command(rename_all = "snake_case")]
fn term_write(terms: State<'_, Terminals>, id: u32, data: String) -> Result<(), String> {
    terms.write(id, data.as_bytes()).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn term_resize(terms: State<'_, Terminals>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    terms.resize(id, cols, rows).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn term_close(app: tauri::AppHandle, id: u32) -> Result<(), String> {
    blocking(move || {
        app.state::<Terminals>().close(id);
        Ok(())
    })
    .await
}

/*── Source control: git for the folder open in Explorer (local commands only) ──*/

#[tauri::command(rename_all = "snake_case")]
async fn scm_status(path: String) -> Result<Option<scm::RepoStatus>, String> {
    blocking(move || scm::status(&path)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_diff(root: String, path: String, staged: bool) -> Result<scm::FileDiff, String> {
    blocking(move || scm::diff(&root, &path, staged)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_stage(root: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || scm::stage(&root, &paths)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_unstage(root: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || scm::unstage(&root, &paths)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_discard(root: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || scm::discard(&root, &paths)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_commit(root: String, message: String, all: bool) -> Result<String, String> {
    blocking(move || scm::commit(&root, &message, all)).await
}

#[tauri::command]
async fn scm_compare(root: String, path: String, staged: bool) -> Result<compare::Comparison, String> {
    blocking(move || scm::compare(&root, &path, staged)).await
}

#[tauri::command]
async fn scm_skip_backups(root: String) -> Result<(), String> {
    blocking(move || scm::skip_backups(&root)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_init(path: String) -> Result<(), String> {
    blocking(move || scm::init(&path)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn scm_log(root: String) -> Result<Vec<scm::Commit>, String> {
    blocking(move || scm::log(&root, 30)).await
}

/// Text of a PDF the user attached (sent as base64). Runs off the UI thread.
#[tauri::command(rename_all = "snake_case")]
async fn read_pdf_text(data_base64: String) -> Result<String, String> {
    blocking(move || studio_core::pdf_text_apart(&std::env::current_exe()?, data_base64)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn warm_model(core: State<'_, Core>) -> Result<(), String> {
    core.warm_model().await;
    Ok(())
}

/*── What the AI may do: it asks, the user's click on Allow does it ──*/

#[tauri::command(rename_all = "snake_case")]
async fn agent_rules(here: agent::Here, core: State<'_, Core>) -> Result<String, String> {
    Ok(core.agent_rules(&here))
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_now(words: String, here: agent::Here, core: State<'_, Core>) -> Result<agent::Now, String> {
    Ok(core.agent_now(&words, &here).await)
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_warm(system: String, ready: String, core: State<'_, Core>) -> Result<Option<String>, String> {
    Ok(core.agent_warm(system, ready).await)
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_easy(words: String, here: agent::Here, core: State<'_, Core>) -> Result<Option<Vec<agent::Step>>, String> {
    Ok(core.agent_easy(&words, here).await)
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_read(answer: String, here: agent::Here, core: State<'_, Core>) -> Result<Vec<agent::Step>, String> {
    Ok(core.agent_read(&answer, here).await)
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_allow(ticket: u64, sheet: String, core: State<'_, Core>) -> Result<agent::Outcome, String> {
    core.agent_allow(ticket, sheet).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn agent_drop(tickets: Vec<u64>, core: State<'_, Core>) -> Result<(), String> {
    core.agent_drop(&tickets);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
async fn quicker_model(core: State<'_, Core>) -> Result<Option<String>, String> {
    Ok(core.quicker_model().await)
}

/// Is there a newer Taricha? Asks GitHub, on the user's click only.
#[tauri::command(rename_all = "snake_case")]
async fn update_check(app: tauri::AppHandle) -> Result<studio_core::update::Update, String> {
    studio_core::update::check(&app.package_info().version.to_string()).await.map_err(text)
}

/// Open the page with the downloads in the browser.
#[tauri::command(rename_all = "snake_case")]
async fn update_page() -> Result<(), String> {
    blocking(studio_core::update::open_page).await
}

/// Stop the reply being streamed. Dropping the request also stops the server.
#[tauri::command(rename_all = "snake_case")]
async fn chat_cancel(turn: String, active: State<'_, ActiveStreams>) -> Result<(), String> {
    if let Some(task) = active.lock().remove(&turn) {
        task.abort();
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
async fn get_tools(core: State<'_, Core>) -> Result<Vec<studio_core::ToolState>, String> {
    Ok(core.get_tools().await)
}

#[tauri::command(rename_all = "snake_case")]
async fn set_display_mode(
    tool_id: String,
    mode: studio_core::DisplayMode,
    core: State<'_, Core>,
) -> Result<(), String> {
    core.set_display_mode(tool_id, mode).await.map_err(text)
}


#[tauri::command(rename_all = "snake_case")]
async fn connect_tool(tool_id: String, core: State<'_, Core>) -> Result<(), String> {
    core.connect_tool(tool_id).await.map_err(text)
}

/// Look for every bridge app on this computer (Program Files, PATH, /Applications, ...).
#[tauri::command(rename_all = "snake_case")]
async fn scan_tools(core: State<'_, Core>) -> Result<Vec<studio_core::found::ToolFound>, String> {
    Ok(core.scan_tools().await)
}

/// Where the bridge hub listens, whether it runs, and which tools are linked.
#[tauri::command(rename_all = "snake_case")]
async fn hub_status(core: State<'_, Core>) -> Result<bridge_hub::HubStatus, String> {
    Ok(core.hub_status())
}

#[tauri::command(rename_all = "snake_case")]
async fn disconnect_tool(tool_id: String, core: State<'_, Core>) -> Result<(), String> {
    core.disconnect_tool(tool_id).await.map_err(text)
}



/// What is in a file, and which tools on this computer can run or open it.
#[tauri::command(rename_all = "snake_case")]
async fn file_info(path: String, core: State<'_, Core>) -> Result<studio_core::files::FileInfo, String> {
    core.file_info(path).await.map_err(text)
}

/// Run a file in a command-line tool; answers when it ends.
#[tauri::command(rename_all = "snake_case")]
async fn run_file(id: usize, path: String, core: State<'_, Core>) -> Result<studio_core::files::RunReport, String> {
    core.run_file(id, path).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
fn stop_run(core: State<'_, Core>) {
    core.stop_run();
}

/// Open a bridge's app; apps with a live link get Taricha's add-on first.
#[tauri::command(rename_all = "snake_case")]
async fn open_tool(tool_id: String, another: Option<bool>, slot: Option<u32>, core: State<'_, Core>) -> Result<studio_core::launch::Opened, String> {
    core.open_tool(tool_id, another.unwrap_or(false), slot).await.map_err(text)
}

/// Whether other apps' windows can be shown in the workspace on this system.
#[tauri::command]
fn windows_supported() -> bool {
    studio_core::screens::supported()
}

/// The page calls this when apps are connected, so the first click is quick.
#[tauri::command]
async fn warm_screens(core: State<'_, Core>) -> Result<(), String> {
    core.warm_screens().await;
    Ok(())
}

/// Where they can't: a picture (or text) of the work from the app's add-on.
#[tauri::command(rename_all = "snake_case")]
async fn view_tool(tool_id: String, core: State<'_, Core>) -> Result<serde_json::Value, String> {
    core.view_tool(tool_id).await.map_err(text)
}

/// A picture of an app's window; "same" when nothing changed, unless `again`.
#[tauri::command(rename_all = "snake_case")]
async fn shot_tool(tool_id: String, slot: u32, again: bool, parts: Option<bool>, core: State<'_, Core>) -> Result<studio_core::screens::Shot, String> {
    core.shot_tool(tool_id, slot, again, parts.unwrap_or(false)).await.map_err(text)
}

/// Fit the apps' windows to their views; an empty list puts all of them back.
#[tauri::command(rename_all = "snake_case")]
async fn place_tools(
    page: studio_core::screens::Page,
    places: Vec<studio_core::screens::Place>,
    core: State<'_, Core>,
) -> Result<Vec<String>, String> {
    core.place_tools(page, places).await.map_err(text)
}

/// The app's own icon for the taskbar: a PNG, base64.
#[tauri::command(rename_all = "snake_case")]
async fn tool_icon(tool_id: String, core: State<'_, Core>) -> Result<Option<String>, String> {
    core.tool_icon(tool_id).await.map_err(text)
}

/// The windows of connected apps that are on the desktop.
#[tauri::command]
async fn outside_windows(page: studio_core::screens::Page, core: State<'_, Core>) -> Result<Vec<studio_core::screens::Guest>, String> {
    core.outside_windows(page).await.map_err(text)
}

/// Bring a connected app's window to the front: its view, or `window` of it.
#[tauri::command(rename_all = "snake_case")]
async fn focus_tool(tool_id: String, slot: Option<u32>, window: Option<i64>, core: State<'_, Core>) -> Result<bool, String> {
    core.focus_tool(tool_id, slot.unwrap_or(1), window.unwrap_or(0)).await.map_err(text)
}

/// Open a document in its own app. Returns that app's name.
#[tauri::command(rename_all = "snake_case")]
async fn open_file(path: String, core: State<'_, Core>) -> Result<&'static str, String> {
    core.open_file(path).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn get_activity_log(core: State<'_, Core>) -> Result<Vec<String>, String> {
    Ok(core.get_activity_log().await)
}

#[tauri::command(rename_all = "snake_case")]
async fn clear_activity_log(core: State<'_, Core>) -> Result<(), String> {
    core.clear_activity_log().await;
    Ok(())
}

/// Read-only folder listing for the Explorer (names and sizes, never contents).
#[tauri::command(rename_all = "snake_case")]
async fn list_dir(path: String) -> Result<Vec<studio_core::DirEntry>, String> {
    blocking(move || studio_core::list_dir(&path)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn home_dir() -> Result<Option<String>, String> {
    Ok(studio_core::home_dir())
}

/*──────────────── The project folder ────────────────*/
// Only the page calls these, on the user's click. `root` is the open folder.

fn shown(p: std::path::PathBuf) -> String {
    p.to_string_lossy().to_string()
}

#[tauri::command]
async fn places() -> Result<Vec<project::Place>, String> {
    blocking(|| Ok(project::places())).await
}

/// Files to start from, for the New file window.
#[tauri::command]
fn file_starters() -> Vec<project::StarterInfo> {
    project::starters()
}

#[tauri::command(rename_all = "snake_case")]
async fn file_new(root: String, folder: String, name: String, starter: String) -> Result<String, String> {
    blocking(move || project::new_file(&root, &folder, &name, &starter).map(shown)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn folder_new(root: String, folder: String, name: String) -> Result<String, String> {
    blocking(move || project::new_folder(&root, &folder, &name).map(shown)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn project_new(parent: String, name: String) -> Result<String, String> {
    blocking(move || project::new_project(&parent, &name).map(shown)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn files_add(root: String, folder: String, sources: Vec<String>) -> Result<Vec<String>, String> {
    blocking(move || Ok(project::add(&root, &folder, &sources)?.into_iter().map(shown).collect())).await
}

#[tauri::command(rename_all = "snake_case")]
async fn file_copy(root: String, path: String) -> Result<String, String> {
    blocking(move || project::duplicate(&root, &path).map(shown)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn file_rename(root: String, path: String, name: String) -> Result<String, String> {
    blocking(move || project::rename(&root, &path, &name).map(shown)).await
}

/// To the recycle bin.
#[tauri::command(rename_all = "snake_case")]
async fn file_trash(root: String, path: String) -> Result<String, String> {
    blocking(move || project::trash(&root, &path)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn file_untrash(root: String, path: String, from: String) -> Result<(), String> {
    blocking(move || project::untrash(&root, &path, &from)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn file_move(root: String, path: String, to: String) -> Result<String, String> {
    blocking(move || project::move_to(&root, &path, &to).map(shown)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn file_move_into(root: String, folder: String, path: String) -> Result<String, String> {
    blocking(move || project::move_into(&root, &folder, &path).map(shown)).await
}

#[tauri::command]
async fn text_open(root: String, path: String) -> Result<versions::Text, String> {
    blocking(move || versions::open(&root, &path)).await
}

#[tauri::command]
async fn text_save(root: String, path: String, text: String, seen: String) -> Result<String, String> {
    blocking(move || versions::save(&root, &path, &text, &seen)).await
}

#[tauri::command]
async fn text_stamps(root: String, paths: Vec<String>) -> Result<Vec<String>, String> {
    blocking(move || Ok(versions::stamps(&root, &paths))).await
}

#[tauri::command]
async fn file_timeline(root: String, path: String) -> Result<Vec<versions::Version>, String> {
    blocking(move || versions::timeline(&root, &path)).await
}

#[tauri::command]
async fn version_text(root: String, path: String, id: String) -> Result<Option<String>, String> {
    blocking(move || versions::version_text(&root, &path, &id)).await
}

#[tauri::command]
async fn version_compare(root: String, path: String, id: String) -> Result<compare::Comparison, String> {
    blocking(move || versions::compare(&root, &path, &id)).await
}

#[tauri::command]
async fn version_copy(root: String, path: String, id: String) -> Result<String, String> {
    blocking(move || versions::copy(&root, &path, &id)).await
}

#[tauri::command]
async fn version_restore(root: String, path: String, id: String) -> Result<String, String> {
    blocking(move || versions::restore(&root, &path, &id)).await
}

#[tauri::command]
async fn replace_places(root: String, find: String, case: bool) -> Result<Vec<versions::Place>, String> {
    blocking(move || versions::places(&root, &find, case)).await
}

#[tauri::command]
async fn replace_do(root: String, paths: Vec<String>, find: String, to: String, case: bool) -> Result<Vec<versions::Replaced>, String> {
    blocking(move || versions::replace(&root, &paths, &find, &to, case)).await
}

#[tauri::command]
async fn file_reveal(path: String) -> Result<(), String> {
    blocking(move || project::reveal(&path)).await
}

#[tauri::command]
fn path_text(path: String) -> String {
    project::path_text(&path)
}

/// A path the user typed, as this system writes it.
#[tauri::command]
fn path_here(path: String) -> String {
    connect::own_path(&path)
}

#[tauri::command]
async fn project_zip(root: String) -> Result<project::Packed, String> {
    blocking(move || project::zip(&root)).await
}

type Finder = std::sync::Arc<project::Search>;

#[tauri::command]
fn file_search(root: String, text: String, finder: State<'_, Finder>) -> Result<u64, String> {
    finder.start(&root, &text).map_err(|e| format!("{e:#}"))
}

#[tauri::command(rename_all = "snake_case")]
async fn file_search_more(turn: u64, from: usize, finder: State<'_, Finder>) -> Result<project::Found, String> {
    let f = finder.inner().clone();
    blocking(move || Ok(f.more(turn, from))).await
}

#[tauri::command]
fn file_search_stop(finder: State<'_, Finder>) {
    finder.stop();
}

/*──────────────── Connections between apps ────────────────*/
// Only the page calls these, on the user's click.

#[tauri::command]
async fn conn_list(core: State<'_, Core>) -> Result<Vec<connect::View>, String> {
    let c = core.connections.clone();
    blocking(move || Ok(c.views())).await
}

/// The tools a connection can go to.
#[tauri::command]
fn conn_targets() -> Vec<&'static str> {
    connect::targets()
}

/// What can go over a line: live parts, and which files.
#[tauri::command]
fn conn_ways(from: String, to: String) -> Result<connect::Ways, String> {
    connect::ways(&from, &to).map_err(text)
}

/// What a connection would do, or why it can't.
#[tauri::command(rename_all = "snake_case")]
async fn conn_check(mut connection: connect::Connection) -> Result<connect::Plan, String> {
    connection.file = connect::own_path(&connection.file);
    blocking(move || connect::check(&connection)).await
}

/// Save the connections of one group: all of them, in order.
#[tauri::command(rename_all = "snake_case")]
async fn conn_save(connections: Vec<connect::Connection>, core: State<'_, Core>) -> Result<Vec<connect::Connection>, String> {
    let c = core.connections.clone();
    blocking(move || c.save(connections)).await
}

/// Delete one connection, or all of a group by its id.
#[tauri::command(rename_all = "snake_case")]
async fn conn_delete(id: String, core: State<'_, Core>) -> Result<(), String> {
    let c = core.connections.clone();
    blocking(move || c.delete(&id)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn conn_start(id: String, core: State<'_, Core>) -> Result<(), String> {
    core.start_connection(id).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn conn_stop(id: String, core: State<'_, Core>) -> Result<(), String> {
    core.stop_connection(id).await.map_err(text)
}

#[tauri::command]
async fn conn_stop_all(core: State<'_, Core>) -> Result<(), String> {
    core.connections.stop_all();
    Ok(())
}

/// Move a slider of a running script.
#[tauri::command(rename_all = "snake_case")]
async fn conn_control(id: String, name: String, value: serde_json::Value, core: State<'_, Core>) -> Result<(), String> {
    core.connections.control(&id, &name, value).await.map_err(text)
}

/// Which number in FreeCAD gives the shape the user made of a copy in Blender. Changes nothing.
#[tauri::command(rename_all = "snake_case")]
async fn conn_size_find(id: String, core: State<'_, Core>) -> Result<connect::Sizes, String> {
    core.connections.size_find(&id).await.map_err(text)
}

/// Change that number, after the user's yes.
#[tauri::command(rename_all = "snake_case")]
async fn conn_size_set(id: String, part: String, size: connect::Size, core: State<'_, Core>) -> Result<(), String> {
    core.connections.size_set(&id, &part, &size).await.map_err(text)
}

/// Show the connection's file in VS Code.
#[tauri::command(rename_all = "snake_case")]
async fn conn_show(id: String, core: State<'_, Core>) -> Result<(), String> {
    core.show_connection_file(id).await.map_err(text)
}

/// The file that is open in a linked app.
#[tauri::command(rename_all = "snake_case")]
async fn conn_open_file(tool_id: String, core: State<'_, Core>) -> Result<Option<String>, String> {
    Ok(core.open_file_of(tool_id).await)
}

/// Save what a running script moves as an animation and a table.
#[tauri::command(rename_all = "snake_case")]
async fn conn_motion(id: String, seconds: f64, core: State<'_, Core>) -> Result<Vec<String>, String> {
    let made = core.connections.motion(&id, seconds).await.map_err(text)?;
    Ok(made.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
}

/*──────────────── Formulas, materials and tables ────────────────*/
// Only the page calls these, on the user's click or typing.

#[tauri::command]
fn formulas_uses() -> Vec<formulas::Use> {
    formulas::uses()
}

#[tauri::command]
async fn formulas_load() -> Result<String, String> {
    blocking(formulas::load).await
}

/// Work the sheet out; `save` also keeps it for the next start.
#[tauri::command(rename_all = "snake_case")]
async fn formulas_work(sheet: String, t: f64, save: bool) -> Result<Vec<glue::formula::Row>, String> {
    blocking(move || {
        let rows = glue::formula::work(&sheet, t);
        if save {
            formulas::keep(&sheet)?;
        }
        Ok(rows)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_take(path: String) -> Result<String, String> {
    blocking(move || formulas::take(&path)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_write(tool_id: String, sheet: String, t: f64, folder: String) -> Result<String, String> {
    blocking(move || formulas::write(&tool_id, &sheet, t, &folder).map(|p| p.to_string_lossy().to_string())).await
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_send(tool_id: String, sheet: String, t: f64, core: State<'_, Core>) -> Result<formulas::Sent, String> {
    core.formulas_send(tool_id, sheet, t).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_example(tool_id: String, core: State<'_, Core>) -> Result<(), String> {
    core.formulas_example(tool_id).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_read(tool_id: String, sheet: String, t: f64, core: State<'_, Core>) -> Result<formulas::Read, String> {
    core.formulas_read(tool_id, sheet, t).await.map_err(text)
}

/// The formulas the user made in the app itself.
#[tauri::command(rename_all = "snake_case")]
async fn formulas_own(tool_id: String, core: State<'_, Core>) -> Result<formulas::Own, String> {
    core.formulas_own(tool_id).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_give(tool_id: String, sheet: String, names: Vec<String>, core: State<'_, Core>) -> Result<(), String> {
    core.formulas_give(tool_id, sheet, names).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn formulas_test(tool_id: String, sheet: String, t: f64, core: State<'_, Core>) -> Result<Vec<formulas::Tested>, String> {
    core.formulas_test(tool_id, sheet, t).await.map_err(text)
}

#[tauri::command]
async fn packs() -> Result<Vec<formulas::Pack>, String> {
    blocking(formulas::packs).await
}

/// The sheet lines of a skill pack with the settings the user filled in.
#[tauri::command]
async fn pack_lines(id: String, values: std::collections::HashMap<String, String>) -> Result<String, String> {
    blocking(move || formulas::pack_lines(&id, &values)).await
}

#[tauri::command]
fn materials() -> &'static [glue::material::Material] {
    glue::material::MATERIALS
}

#[tauri::command]
fn material_text(id: String) -> Result<String, String> {
    formulas::solver_text(&id).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn part_measure(tool_id: String, core: State<'_, Core>) -> Result<serde_json::Value, String> {
    core.part_measure(tool_id).await.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
async fn part_material(tool_id: String, id: String, core: State<'_, Core>) -> Result<u64, String> {
    core.part_material(tool_id, id).await.map_err(text)
}

#[tauri::command]
async fn table_read(path: String) -> Result<serde_json::Value, String> {
    blocking(move || formulas::table(&path)).await
}

/// Write the example script for an app in a folder; returns its path.
#[tauri::command(rename_all = "snake_case")]
async fn conn_example(tool_id: String, folder: String) -> Result<String, String> {
    blocking(move || connect::example(&tool_id, connect::own_path(&folder).as_ref()).map(|p| p.to_string_lossy().to_string())).await
}
