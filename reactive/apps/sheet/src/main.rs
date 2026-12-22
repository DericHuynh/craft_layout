//! `sheet [FILE.csv] [-e COMMANDS]...`: runs the commands, or reads them
//! from standard input.

use craft_sheet::repl::{HELP, Repl};
use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut repl = Repl::default();
    let mut commands = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("sheet [FILE.csv] [-e COMMANDS]...\n\n{HELP}");
                return ExitCode::SUCCESS;
            }
            "-e" => match args.next() {
                Some(c) => commands.push(c),
                None => {
                    eprintln!("sheet: -e needs commands");
                    return ExitCode::from(2);
                }
            },
            path => {
                if let Err(why) = repl.open(path.into()) {
                    eprintln!("sheet: {why}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    let mut failed = false;
    let mut run = |repl: &mut Repl, line: &str| {
        let result = repl.run(line);
        failed |= result.is_err();
        let mut out = std::io::stdout().lock();
        let printed = match result {
            Ok(text) => out.write_all(text.as_bytes()).and_then(|()| out.flush()),
            Err(why) => {
                eprintln!("{why}");
                Ok(())
            }
        };
        // The reader of a pipe went away.
        repl.done |= printed.is_err();
    };
    if commands.is_empty() {
        let stdin = std::io::stdin();
        let prompt = stdin.is_terminal();
        let mut line = String::new();
        while !repl.done {
            if prompt {
                print!("> ");
                let _ = std::io::stdout().flush();
            }
            line.clear();
            match stdin.lock().read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => run(&mut repl, line.trim_end_matches(['\n', '\r'])),
                Err(e) => {
                    eprintln!("sheet: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    for line in commands {
        if repl.done {
            break;
        }
        run(&mut repl, &line);
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
