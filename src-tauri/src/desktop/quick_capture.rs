use crate::error::{AppError, Result};
use tauri::{App, AppHandle, Emitter, Manager, WebviewWindow, Window, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

// A janela é criada oculta pelo tauri.conf.json junto com a principal.
const LABEL: &str = "quick-capture";

pub fn setup(app: &App) {
    if let Err(error) = app
        .global_shortcut()
        .on_shortcut("Ctrl+Shift+Space", |app, _, event| {
            if event.state == ShortcutState::Pressed {
                toggle_from_desktop(app);
            }
        })
    {
        tracing::warn!(%error, "Atalho Ctrl+Shift+Space indisponível. Use a captura rápida pela bandeja.");
    }
}

fn window(app: &AppHandle) -> Result<WebviewWindow> {
    app.get_webview_window(LABEL).ok_or(AppError::MissingWindow)
}

pub fn show(app: &AppHandle) -> Result<()> {
    let window = window(app)?;
    window.center()?;
    window.show()?;
    window.set_focus()?;
    app.emit_to(LABEL, "myhub://quick-capture-opened", ())?;
    Ok(())
}

pub fn hide(app: &AppHandle) -> Result<()> {
    window(app)?.hide()?;
    Ok(())
}

pub fn toggle(app: &AppHandle) -> Result<()> {
    if window(app)?.is_visible()? {
        hide(app)
    } else {
        show(app)
    }
}

pub fn toggle_from_desktop(app: &AppHandle) {
    if let Err(error) = toggle(app) {
        tracing::warn!(%error, "Não foi possível alternar a captura rápida");
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != LABEL {
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
        WindowEvent::Focused(false) => (),
        _ => return,
    }
    if let Err(error) = window.hide() {
        tracing::warn!(%error, "Não foi possível ocultar a captura rápida");
    }
}
