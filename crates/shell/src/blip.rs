use std::process::{Command, Stdio};

pub fn send(files: &[String], at: (i32, i32)) -> bool {
    let run = || -> std::io::Result<bool> {
        let mut child = Command::new(std::env::current_exe()?).arg("--blip").arg(at.0.to_string()).arg(at.1.to_string()).stdin(Stdio::piped()).spawn()?;
        let written = child.stdin.take().is_some_and(|pipe| serde_json::to_writer(pipe, files).is_ok());
        Ok(child.wait()?.success() && written)
    };
    run().unwrap_or(false)
}

pub fn choose(x: &str, y: &str) -> windows::core::Result<()> {
    use windows::Win32::Foundation::E_INVALIDARG;
    let at = (x.parse().map_err(|_| E_INVALIDARG)?, y.parse().map_err(|_| E_INVALIDARG)?);
    let files: Vec<String> = serde_json::from_reader(std::io::stdin().lock()).map_err(|_| E_INVALIDARG)?;
    smooth_platform::blip::choose(&files, at)
}
