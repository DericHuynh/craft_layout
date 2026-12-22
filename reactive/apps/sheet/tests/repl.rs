use craft_sheet::repl::Repl;

fn run(repl: &mut Repl, lines: &[&str]) -> String {
    lines.iter().map(|l| repl.run(l).unwrap_or_else(|e| format!("error: {e}\n"))).collect()
}

#[test]
fn a_session() {
    let mut r = Repl::default();
    let out = run(
        &mut r,
        &[
            "A1 = item; B1 = price; C1 = with tax; E1 = 0.2",
            "A2 = tea; B2 = 3; A3 = pot; B3 = 25",
            "C2 = =B2*(1+$E$1); fill C2 C3:C3; B4 = =SUM(B2:B3); C4 = =SUM(C2:C3)",
            "show A1:C4",
            "watch C4",
            "E1 = 0.1",
            "stats",
            "undo",
            "why C3",
            "uses B3",
            "get C3; get A2; get Z9",
        ],
    );
    let stats = out.lines().find(|l| l.contains("evaluated")).unwrap().to_string();
    assert!(stats.starts_with("3 formulas evaluated"), "{stats}");
    let out = out.replace(&format!("{stats}\n"), "");
    assert_eq!(
        out,
        "    A      B       C\n\
         1  item  price  with tax\n\
         2  tea       3       3.6\n\
         3  pot      25        30\n\
         4           28      33.6\n\
         ~ C4 = 33.6\n\
         ~ C4 = 30.8\n\
         ~ C4 = 33.6\n\
         C3 = 30   =B3*(1+$E$1)\n  B3 = 25\n  E1 = 0.2\n\
         C3 = 30   =B3*(1+$E$1)\nB4 = 28   =SUM(B2:B3)\n\
         C3 = 30   =B3*(1+$E$1)\nA2 = tea\nZ9 = \n"
    );
}

#[test]
fn errors_say_what_is_wrong() {
    let mut r = Repl::default();
    for (line, want) in [("undo", "nothing to undo"), ("frob", "unknown command"), ("get 7", "expected a cell"), ("fill A1", "expected a cell and a range"), ("save", "save where"), ("open /no/such", "No such file"), ("show A1:ZZZ1048576", "too many")] {
        let e = r.run(line).unwrap_err();
        assert!(e.contains(want), "{line}: {e}");
    }
    assert_eq!(r.run("A1 = =SUM(").unwrap(), "A1: unexpected end\n");
    assert_eq!(r.run("get A1").unwrap(), "A1 = #SYNTAX!   =SUM(\n");
    // A semicolon in a string does not end the edit.
    assert_eq!(r.run("A1 = =\"a;b\"; get A1").unwrap(), "A1 = a;b   =\"a;b\"\n");
}

#[test]
fn files_keep_formulas() {
    let dir = std::env::temp_dir().join(format!("craft-sheet-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (file, values) = (dir.join("s.csv"), dir.join("v.csv"));
    let mut r = Repl::default();
    run(&mut r, &["A1 = 2; B2 = =A1*3; C1 = a, \"b\"; D1 = '007"]);
    r.run(&format!("save {}", file.display())).unwrap();
    r.run(&format!("export {}", values.display())).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "2,,\"a, \"\"b\"\"\",'007\n,=A1*3\n");
    assert_eq!(std::fs::read_to_string(&values).unwrap(), "2,,\"a, \"\"b\"\"\",007\n,6\n");
    let mut again = Repl::default();
    again.open(file).unwrap();
    assert_eq!(again.run("A1 = 5; get B2; get D1").unwrap(), "B2 = 15   =A1*3\nD1 = 007   '007\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
