use async_channel::Receiver;
use craft_ui::events::{Key, KeyEvent};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    path::Path,
    thread,
};

pub struct Terminal {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    pub parser: vt100::Parser,
}
fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}
impl Terminal {
    pub fn start(root: &Path) -> Result<(Self, Receiver<Vec<u8>>), String> {
        let pair = native_pty_system()
            .openpty(size(10, 100))
            .map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let shell = std::env::var_os(if cfg!(windows) { "COMSPEC" } else { "SHELL" })
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "cmd.exe".into()
                } else {
                    "/bin/sh".into()
                }
            });
        let mut command = CommandBuilder::new(shell);
        command.cwd(root);
        command.env("TERM", "xterm-256color");
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| e.to_string())?;
        drop(pair.slave);
        let (tx, rx) = async_channel::bounded(64);
        thread::spawn(move || {
            let mut bytes = [0; 8192];
            while let Ok(n) = reader.read(&mut bytes) {
                if n == 0 || tx.send_blocking(bytes[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok((
            Self {
                master: pair.master,
                writer,
                child,
                parser: vt100::Parser::new(10, 100, 3000),
            },
            rx,
        ))
    }
    pub fn send(&mut self, data: &str) -> std::io::Result<()> {
        self.writer.write_all(data.as_bytes())?;
        self.writer.flush()
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        if self.parser.screen().size() != (rows, cols)
            && self.master.resize(size(rows, cols)).is_ok()
        {
            self.parser.screen_mut().set_size(rows, cols);
        }
    }
    pub fn display(&self) -> String {
        let screen = self.parser.screen();
        let (r, c) = screen.cursor_position();
        let mut lines = screen.rows(0, screen.size().1).collect::<Vec<_>>();
        if !screen.hide_cursor()
            && let Some(line) = lines.get_mut(r as usize)
        {
            while line.chars().count() < c as usize {
                line.push(' ')
            }
            let at = line
                .char_indices()
                .nth(c as usize)
                .map_or(line.len(), |(i, _)| i);
            line.insert(at, '▏');
        }
        lines.join("\n")
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub fn input(e: &KeyEvent) -> Option<String> {
    Some(match e.key {
        Key::Char(c) if e.modifiers.control && c.is_ascii_alphabetic() => {
            ((c.to_ascii_lowercase() as u8 - 96) as char).to_string()
        }
        Key::Char(c) => c.to_string(),
        Key::Enter => "\r".into(),
        Key::Space => " ".into(),
        Key::Backspace => "\x7f".into(),
        Key::Tab => "\t".into(),
        Key::Escape => "\x1b".into(),
        Key::Up => "\x1b[A".into(),
        Key::Down => "\x1b[B".into(),
        Key::Right => "\x1b[C".into(),
        Key::Left => "\x1b[D".into(),
        Key::Home => "\x1b[H".into(),
        Key::End => "\x1b[F".into(),
        Key::Delete => "\x1b[3~".into(),
        _ => return None,
    })
}
