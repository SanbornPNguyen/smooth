use std::process::{Command, Stdio};

use std::io::{BufRead, Write};
pub struct Picker {
    pub title: String,
    pub names: Vec<String>,
    pub page: usize,
    pub reply: std::sync::mpsc::Sender<usize>,
}
pub fn send(files: &[String], at: (i32, i32), select: impl FnOnce(Vec<String>) -> Option<usize>) -> bool {
    let run = || -> std::io::Result<bool> {
        let mut child = Command::new(std::env::current_exe()?).arg("--blip").arg(at.0.to_string()).arg(at.1.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let exchange = || -> std::io::Result<()> {
            let mut pipe = child.stdin.take().unwrap();
            writeln!(pipe, "{}", serde_json::to_string(files)?)?;
            let mut line = String::new();
            if std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)? != 0 {
                if let Some(i) = select(serde_json::from_str(&line)?) {
                    writeln!(pipe, "{i}")?;
                }
            }
            Ok(())
        };
        let result = exchange();
        Ok(child.wait()?.success() && result.is_ok())
    };
    run().unwrap_or(false)
}

pub fn choose(x: &str, y: &str) -> windows::core::Result<()> {
    use windows::Win32::Foundation::E_INVALIDARG;
    let at = (x.parse().map_err(|_| E_INVALIDARG)?, y.parse().map_err(|_| E_INVALIDARG)?);
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|_| E_INVALIDARG)?;
    let files: Vec<String> = serde_json::from_str(&line).map_err(|_| E_INVALIDARG)?;
    smooth_platform::blip::choose(&files, at, |names| {
        writeln!(std::io::stdout(), "{}", serde_json::to_string(names).map_err(|_| E_INVALIDARG)?).map_err(|_| E_INVALIDARG)?;
        line.clear();
        std::io::stdin().read_line(&mut line).map_err(|_| E_INVALIDARG)?;
        Ok(line.trim().parse().ok())
    })
}
