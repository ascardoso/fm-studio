use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

const APP_NAME: &str = "FM Studio";

/// Counters for the MIDI input callback, shown in the UI to find where incoming data stops.
#[derive(Default)]
struct RxStats {
    messages: AtomicU64,
    bytes: AtomicU64,
    sysex: AtomicU64,
    emit_errors: AtomicU64,
}

#[derive(Serialize)]
struct RxStatsInfo {
    messages: u64,
    bytes: u64,
    sysex: u64,
    emit_errors: u64,
}

#[derive(Default)]
struct MidiState {
    output: Mutex<Option<MidiOutputConnection>>,
    input: Mutex<Option<MidiInputConnection<()>>>,
    stats: Arc<RxStats>,
}


#[derive(Serialize)]
struct MidiPortInfo {
    index: usize,
    name: String,
}

/// Payload of the "midi-message" event sent to the frontend.
#[derive(Clone, Serialize)]
struct MidiMessageEvent {
    timestamp: u64,
    bytes: Vec<u8>,
}

fn midi_error(context: &str, error: impl std::fmt::Display) -> String {
    format!("{context}: {error}")
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|e| midi_error("MIDI state lock failed", e))
}

/// Checks that `bytes` is exactly one well-formed MIDI message:
/// a channel/system message of the correct length, or a framed SysEx.
fn validate_midi_message(bytes: &[u8]) -> Result<(), String> {
    let status = *bytes.first().ok_or("MIDI message cannot be empty")?;

    if status < 0x80 {
        return Err("First byte must be a status byte (0x80 or higher)".into());
    }

    // System Exclusive: F0 <7-bit data...> F7
    if status == 0xF0 {
        if bytes.len() < 3 || bytes.last() != Some(&0xF7) {
            return Err("SysEx must start with F0 and end with F7".into());
        }
        if bytes[1..bytes.len() - 1].iter().any(|b| *b > 0x7F) {
            return Err("SysEx data bytes must be 7-bit (0x00-0x7F)".into());
        }
        return Ok(());
    }

    let expected_len = match status & 0xF0 {
        0x80 | 0x90 | 0xA0 | 0xB0 | 0xE0 => 3,
        0xC0 | 0xD0 => 2,
        _ => match status {
            0xF1 | 0xF3 => 2,
            0xF2 => 3,
            0xF6 | 0xF8 | 0xFA | 0xFB | 0xFC | 0xFE | 0xFF => 1,
            _ => return Err(format!("Unsupported status byte {status:02X}")),
        },
    };

    if bytes.len() != expected_len {
        return Err(format!(
            "Status {status:02X} needs {expected_len} byte(s), got {}",
            bytes.len()
        ));
    }
    if bytes[1..].iter().any(|b| *b > 0x7F) {
        return Err("Data bytes must be 7-bit (0x00-0x7F)".into());
    }
    Ok(())
}

#[tauri::command]
fn midi_list_ports() -> Result<Vec<MidiPortInfo>, String> {
    let midi_out =
        MidiOutput::new(APP_NAME).map_err(|e| midi_error("Cannot initialize MIDI output", e))?;

    Ok(midi_out
        .ports()
        .iter()
        .enumerate()
        .map(|(index, port)| MidiPortInfo {
            index,
            name: midi_out
                .port_name(port)
                .unwrap_or_else(|_| "Unknown MIDI output".to_string()),
        })
        .collect())
}

#[tauri::command]
fn midi_list_inputs() -> Result<Vec<MidiPortInfo>, String> {
    let midi_in =
        MidiInput::new(APP_NAME).map_err(|e| midi_error("Cannot initialize MIDI input", e))?;

    Ok(midi_in
        .ports()
        .iter()
        .enumerate()
        .map(|(index, port)| MidiPortInfo {
            index,
            name: midi_in
                .port_name(port)
                .unwrap_or_else(|_| "Unknown MIDI input".to_string()),
        })
        .collect())
}

#[tauri::command]
fn midi_connect_output(index: usize, state: State<'_, MidiState>) -> Result<String, String> {
    let midi_out =
        MidiOutput::new(APP_NAME).map_err(|e| midi_error("Cannot initialize MIDI output", e))?;

    let ports = midi_out.ports();
    let port = ports
        .get(index)
        .ok_or_else(|| format!("MIDI output port {index} does not exist"))?;

    let name = midi_out
        .port_name(port)
        .map_err(|e| midi_error("Cannot read MIDI port name", e))?;

    let connection = midi_out
        .connect(port, "fm-studio-output")
        .map_err(|e| midi_error("Cannot connect to MIDI output", e))?;

    // Replacing the old connection drops (closes) it.
    *lock(&state.output)? = Some(connection);

    Ok(format!("Connected MIDI output: {name}"))
}

/// Connects a MIDI input and forwards every incoming message to the
/// frontend as a "midi-message" event. SysEx is NOT filtered out
/// (midir ignores it by default unless told otherwise).
#[tauri::command]
fn midi_connect_input(
    index: usize,
    app: AppHandle,
    state: State<'_, MidiState>,
) -> Result<String, String> {
    let mut midi_in =
        MidiInput::new(APP_NAME).map_err(|e| midi_error("Cannot initialize MIDI input", e))?;

    // Keep SysEx and Active Sensing (the UI uses it to show that the input cable is alive);
    // drop the timing clock, which can arrive many times per second.
    midi_in.ignore(Ignore::Time);

    let ports = midi_in.ports();
    let port = ports
        .get(index)
        .ok_or_else(|| format!("MIDI input port {index} does not exist"))?;

    let name = midi_in
        .port_name(port)
        .map_err(|e| midi_error("Cannot read MIDI port name", e))?;

    let handle = app.clone();
    let stats = state.stats.clone();
    for counter in [&stats.messages, &stats.bytes, &stats.sysex, &stats.emit_errors] {
        counter.store(0, Ordering::Relaxed);
    }
    let connection = midi_in
        .connect(
            port,
            "fm-studio-input",
            move |timestamp, message, _| {
                stats.messages.fetch_add(1, Ordering::Relaxed);
                stats.bytes.fetch_add(message.len() as u64, Ordering::Relaxed);
                if message.first() == Some(&0xF0) {
                    stats.sysex.fetch_add(1, Ordering::Relaxed);
                }
                if handle
                    .emit(
                        "midi-message",
                        MidiMessageEvent {
                            timestamp,
                            bytes: message.to_vec(),
                        },
                    )
                    .is_err()
                {
                    stats.emit_errors.fetch_add(1, Ordering::Relaxed);
                }
            },
            (),
        )
        .map_err(|e| midi_error("Cannot connect to MIDI input", e))?;

    *lock(&state.input)? = Some(connection);

    Ok(format!("Connected MIDI input: {name}"))
}

/// Sends exactly one well-formed MIDI message (including framed SysEx).
/// How much the MIDI input callback has received since the input was connected.
#[tauri::command]
fn midi_input_stats(state: State<'_, MidiState>) -> RxStatsInfo {
    let s = &state.stats;
    RxStatsInfo {
        messages: s.messages.load(Ordering::Relaxed),
        bytes: s.bytes.load(Ordering::Relaxed),
        sysex: s.sysex.load(Ordering::Relaxed),
        emit_errors: s.emit_errors.load(Ordering::Relaxed),
    }
}

/// Used for dump requests and test messages.
#[tauri::command]
fn midi_send_message(bytes: Vec<u8>, state: State<'_, MidiState>) -> Result<String, String> {
    validate_midi_message(&bytes)?;

    let mut output = lock(&state.output)?;
    let connection = output
        .as_mut()
        .ok_or_else(|| "Connect a MIDI output first".to_string())?;

    connection
        .send(&bytes)
        .map_err(|e| midi_error("MIDI send failed", e))?;

    Ok(format!("Sent MIDI bytes: {bytes:02X?}"))
}

#[tauri::command]
fn midi_disconnect_output(state: State<'_, MidiState>) -> Result<String, String> {
    *lock(&state.output)? = None;
    Ok("MIDI output disconnected".to_string())
}

#[tauri::command]
fn midi_disconnect_input(state: State<'_, MidiState>) -> Result<String, String> {
    *lock(&state.input)? = None;
    Ok("MIDI input disconnected".to_string())
}

const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Serialize)]
struct LibraryFile {
    path: String,
    json: Option<String>,
}

fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| midi_error("Cannot find app data directory", e))?;
    std::fs::create_dir_all(&dir).map_err(|e| midi_error("Cannot create app data directory", e))?;
    Ok(dir.join("library.json"))
}

/// Loads the auto-saved library (None if it does not exist yet).
#[tauri::command]
fn library_load(app: AppHandle) -> Result<LibraryFile, String> {
    let path = library_path(&app)?;
    let json = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(midi_error("Cannot read library file", e)),
    };
    Ok(LibraryFile {
        path: path.display().to_string(),
        json,
    })
}

/// Saves the library atomically (temp file + rename) and keeps one
/// previous copy as library.json.bak.
#[tauri::command]
fn library_save(app: AppHandle, json: String) -> Result<String, String> {
    if json.len() as u64 > MAX_FILE_BYTES {
        return Err("Library is too large to save".into());
    }
    serde_json::from_str::<serde_json::Value>(&json)
        .map_err(|e| midi_error("Refusing to save invalid JSON", e))?;

    let path = library_path(&app)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| midi_error("Cannot write library file", e))?;
    if path.exists() {
        let _ = std::fs::copy(&path, path.with_extension("json.bak"));
    }
    std::fs::rename(&tmp, &path).map_err(|e| midi_error("Cannot replace library file", e))?;
    Ok(path.display().to_string())
}

fn checked_json_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let is_json = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    if is_json {
        Ok(p)
    } else {
        Err("Only .json files are supported".into())
    }
}

/// Writes a user-chosen export file (path comes from the save dialog).
#[tauri::command]
fn write_text_file(path: String, contents: String) -> Result<(), String> {
    let p = checked_json_path(&path)?;
    if contents.len() as u64 > MAX_FILE_BYTES {
        return Err("File is too large".into());
    }
    std::fs::write(p, contents).map_err(|e| midi_error("Cannot write file", e))
}

/// Writes raw bytes to a user-chosen .syx file (path comes from the save dialog).
#[tauri::command]
fn write_binary_file(path: String, bytes: Vec<u8>) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let is_syx = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("syx"))
        .unwrap_or(false);
    if !is_syx {
        return Err("Only .syx files are supported".into());
    }
    if bytes.len() > 1024 * 1024 {
        return Err("File is too large for a SysEx export".into());
    }
    std::fs::write(p, bytes).map_err(|e| midi_error("Cannot write file", e))
}

/// Reads a user-chosen .syx file as raw bytes (path comes from the open dialog).
#[tauri::command]
fn read_binary_file(path: String) -> Result<Vec<u8>, String> {
    let p = PathBuf::from(&path);
    let is_syx = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("syx"))
        .unwrap_or(false);
    if !is_syx {
        return Err("Only .syx files are supported".into());
    }
    let meta = std::fs::metadata(&p).map_err(|e| midi_error("Cannot read file", e))?;
    if meta.len() > 1024 * 1024 {
        return Err("File is too large for a SysEx import".into());
    }
    std::fs::read(p).map_err(|e| midi_error("Cannot read file", e))
}

/// Reads a user-chosen import file (path comes from the open dialog).
#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    let p = checked_json_path(&path)?;
    let meta = std::fs::metadata(&p).map_err(|e| midi_error("Cannot read file", e))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err("File is too large".into());
    }
    std::fs::read_to_string(p).map_err(|e| midi_error("Cannot read file", e))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(MidiState::default())
        .invoke_handler(tauri::generate_handler![
            midi_list_ports,
            midi_list_inputs,
            midi_connect_output,
            midi_connect_input,
            midi_input_stats,
            midi_send_message,
            midi_disconnect_output,
            midi_disconnect_input,
            library_load,
            library_save,
            write_text_file,
            read_text_file,
            read_binary_file,
            write_binary_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
