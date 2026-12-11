// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Fixed OCR helper mode (item 8): when the engine runs this
    // app's own binary as its `extract --ocr` command for a scanned
    // PDF page, do the OCR work and exit — never open the GUI, and
    // never reach the single-instance plugin (which would forward
    // the helper arguments to the running window as file paths).
    // The argument shape is locked by the core; anything else falls
    // through to the normal GUI launch.
    // args_os + lossy: a non-Unicode argv (legal NTFS path) must
    // degrade gracefully, not panic before any window (APP-9).
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if args.get(1).map(String::as_str) == Some("--weavon-ocr-page") {
        std::process::exit(weavon_gui_core::extract::ocr_page_helper_main(&args));
    }
    weavon_gui_lib::run()
}
