// An ordinary std program: nothing in it knows about the shell.
use std::io::{self, BufRead, IsTerminal, Read, Write};
extern "C" { #[link_name = "__imp_ExitToShell"] fn exit_to_shell(); }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = a.get(1).map(String::as_str).unwrap_or("");
    let n = || a[2].parse::<u64>().unwrap();
    let code = match m {
        "args" => {
            print!("argc={}", a.len());
            for x in &a[1..] { print!(" [{x}]"); }
            println!(" FOO={} cwd={} tty={}{}{}", std::env::var("FOO").unwrap_or("-".into()), std::env::current_dir().unwrap().display(),
                io::stdin().is_terminal() as u8, io::stdout().is_terminal() as u8, io::stderr().is_terminal() as u8);
            7
        }
        "cat" => { io::copy(&mut io::stdin().lock(), &mut io::stdout().lock()).unwrap(); 0 }
        "yes" => loop { println!("y"); },
        "head" => { for l in io::stdin().lock().lines().take(n() as usize) { println!("{}", l.unwrap()); } 0 }
        "seq" => { let mut o = io::BufWriter::new(io::stdout().lock()); for i in 1..=n() { writeln!(o, "{i}").unwrap(); } 0 }
        "sum" => { let mut s = String::new(); io::stdin().read_to_string(&mut s).unwrap();
            let v: Vec<u64> = s.lines().map(|l| l.parse().unwrap()).collect(); println!("{} lines, sum {}", v.len(), v.iter().sum::<u64>()); 0 }
        "both" => { println!("to stdout"); eprintln!("to stderr"); 0 }
        "ask" => { print!("name? "); io::stdout().flush().unwrap(); let mut l = String::new();
            if io::stdin().read_line(&mut l).unwrap() == 0 { println!("(end)"); 4 } else { print!("hello {l}"); 0 } }
        "sleep" => { std::thread::sleep(std::time::Duration::from_secs(n())); 0 }
        "vanish" => { unsafe { exit_to_shell() }; 0 }
        "abort" => std::process::abort(),
        _ => { eprintln!("kidrs: no such mode"); 2 }
    };
    std::process::exit(code);
}
