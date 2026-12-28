use super::*;
#[derive(Debug, PartialEq, Eq)]
pub struct LaunchArgs {
    pub bench: bool,
    pub initial_dir: Option<PathBuf>,
    pub command: Vec<std::ffi::OsString>,
}

pub fn next_tab_index(cur: usize, len: usize, step: isize) -> usize {
    if len == 0 {
        return 0;
    }
    ((cur as isize + step).rem_euclid(len as isize)) as usize
}

pub fn parse_args<I>(args: I) -> Result<LaunchArgs, &'static str>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    let mut bench = false;
    let mut initial_dir: Option<PathBuf> = None;
    let mut command = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "-e" || arg == "--" || arg == "--execute" {
            command.extend(args);
            if command.is_empty() && arg != "--" {
                return Err("term: falta el comando");
            }
            break;
        } else if arg == "--bench" {
            bench = true;
        } else if arg == "--working-directory" || arg == "-d" {
            if let Some(dir) = args.next() {
                initial_dir = Some(PathBuf::from(dir));
            }
        } else if let Some(s) = arg
            .to_str()
            .and_then(|s| s.strip_prefix("--working-directory="))
        {
            initial_dir = Some(PathBuf::from(s));
        } else if initial_dir.is_none() {
            let p = PathBuf::from(&arg);
            if p.is_dir() {
                initial_dir = Some(p);
            }
        }
    }
    Ok(LaunchArgs {
        bench,
        initial_dir,
        command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_args_handles_working_directory_and_execute() {
        let parsed = parse_args(os(&[
            "--working-directory=/tmp",
            "-e",
            "bash",
            "-c",
            "echo hola mundo",
        ]))
        .expect("valid args");
        assert!(!parsed.bench);
        assert_eq!(parsed.initial_dir, Some(PathBuf::from("/tmp")));
        assert_eq!(parsed.command, os(&["bash", "-c", "echo hola mundo"]));
    }

    #[test]
    fn parse_args_handles_short_dir_bench_and_double_dash() {
        let parsed = parse_args(os(&["--bench", "-d", "/var/tmp", "--", "top", "-d", "1"]))
            .expect("valid args");
        assert!(parsed.bench);
        assert_eq!(parsed.initial_dir, Some(PathBuf::from("/var/tmp")));
        assert_eq!(parsed.command, os(&["top", "-d", "1"]));
    }

    #[test]
    fn parse_args_rejects_empty_execute_flag() {
        assert!(parse_args(os(&["-e"])).is_err());
        assert!(parse_args(os(&["--execute"])).is_err());
        let ok = parse_args(os(&["--"])).expect("bare -- is allowed");
        assert!(ok.command.is_empty());
    }

    #[test]
    fn next_tab_index_wraps_in_both_directions() {
        assert_eq!(next_tab_index(0, 3, 1), 1);
        assert_eq!(next_tab_index(2, 3, 1), 0);
        assert_eq!(next_tab_index(0, 3, -1), 2);
        assert_eq!(next_tab_index(0, 0, 1), 0);
    }
}
