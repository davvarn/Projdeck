use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Opens a folder (or selects/reveals a file) in the native OS file manager.
pub fn open_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if path.is_file() {
            Command::new("explorer")
                .arg("/select,")
                .arg(path)
                .spawn()
                .map_err(|e| format!("Could not open Explorer: {e}"))?;
        } else {
            Command::new("explorer")
                .arg(path)
                .spawn()
                .map_err(|e| format!("Could not open Explorer: {e}"))?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open Finder: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open file manager: {e}"))?;
        Ok(())
    }
}

/// Opens an external HTTP/HTTPS URL in the user's default web browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Invalid URL scheme".into());
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
        Ok(())
    }
}

/// Opens a file with its default OS application without invoking a shell interpreter.
pub fn open_with_default_app(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // Calling explorer.exe directly with a file path invokes ShellExecute safely
        // without cmd.exe metacharacter parsing (&, |, ^, etc.).
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open file: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open file: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open file: {e}"))?;
        Ok(())
    }
}

/// Opens a terminal window rooted at the specified directory without shell string interpolation.
pub fn open_in_terminal(dir: &Path) -> Result<(), String> {
    let target = if dir.is_file() {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };

    #[cfg(target_os = "windows")]
    {
        // Try Windows Terminal directly first (passes path as a discrete argument).
        if Command::new("wt").arg("-d").arg(target).spawn().is_ok() {
            return Ok(());
        }
        // Fallback: launch PowerShell directly with current_dir set (no cmd /C or string interpolation).
        Command::new("powershell")
            .arg("-NoExit")
            .current_dir(target)
            .spawn()
            .map_err(|e| format!("Could not open terminal: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal"])
            .arg(target)
            .spawn()
            .map_err(|e| format!("Could not open Terminal: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("x-terminal-emulator")
            .current_dir(target)
            .spawn()
            .map_err(|e| format!("Could not open terminal: {e}"))?;
        Ok(())
    }
}

/// Opens a folder or file in VS Code (`code` CLI) without invoking `cmd /C`.
pub fn open_in_vscode(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if Command::new("code.cmd").arg(path).spawn().is_ok() {
            return Ok(());
        }
        Command::new("code")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not launch VS Code ('code' not in PATH): {e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        Command::new("code")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not launch VS Code ('code' not in PATH): {e}"))?;
        Ok(())
    }
}

/// Duplicates a file next to itself as `<stem>_copy.<ext>` (incrementing if needed).
pub fn duplicate_file(path: &Path) -> Result<PathBuf, String> {
    if !path.is_file() {
        return Err("Only files can be duplicated with quick duplicate.".into());
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Cannot determine parent folder".to_string())?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    let mut idx = 1u32;
    loop {
        let candidate_name = if idx == 1 {
            format!("{stem}_copy{ext}")
        } else {
            format!("{stem}_copy_{idx}{ext}")
        };
        let dest = parent.join(candidate_name);
        if !dest.exists() {
            fs::copy(path, &dest).map_err(|e| format!("Duplicate failed: {e}"))?;
            return Ok(dest);
        }
        idx += 1;
    }
}

/// Moves a file or folder into `dest_dir`.
pub fn move_to_directory(src: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    if !dest_dir.is_dir() {
        return Err("Destination must be a folder.".into());
    }
    let name = src
        .file_name()
        .ok_or_else(|| "Invalid source path".to_string())?;
    let dest = dest_dir.join(name);
    if dest == src {
        return Ok(dest);
    }
    if dest.exists() {
        return Err(format!(
            "'{}' already exists in {}",
            name.to_string_lossy(),
            dest_dir.display()
        ));
    }
    if src.is_dir() && dest_dir.starts_with(src) {
        return Err("Cannot move a folder inside itself.".into());
    }
    fs::rename(src, &dest).map_err(|e| format!("Move failed: {e}"))?;
    Ok(dest)
}

/// Safely deletes a file or directory after user confirmation.
pub fn delete_path(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| format!("Failed to delete folder: {e}"))
    } else if path.is_file() {
        fs::remove_file(path).map_err(|e| format!("Failed to delete file: {e}"))
    } else {
        Err("Item no longer exists.".into())
    }
}
