//! One test for each format. What they expect is written by hand from its page.

use checks::{ANYTHING, EXAMPLE, HARD, INSIDE, Job, NO_ROWS, REPEATED, Rows};

/// A row and a second one, to read in other ways.
const AB: Rows = &[&["a", "b"], &["1", "2"], &["3", ""]];

#[test]
fn csv() {
    let job = Job("csv");
    job.example(EXAMPLE);
    job.writes(HARD, "a,b-2\n\" edge \",\"two\nlines\"\na\\b\tc,\"x|y, \"\"z\"\"; 'q' & <i>\"\n,=é日🙂#\nnull,007\n");
    job.writes(NO_ROWS, "a,b-2\n");
    job.writes(&[&["a"], &[""], &["x"], &[""]], "a\n\nx\n\n");
    job.reads("a,\"b\"\r\n\"1\",2\r\n3,\"\"", AB);
    job.reads("a,b\n 1 ,\"x\n\"\"\"\n", &[&["a", "b"], &[" 1 ", "x\n\""]]);
    job.refuses(&["a,b\n1\n", "a,b\n1,2,3\n", "a\n\"x\n", "a\n\"x\"y\n", "a\nx\"y\n", "a\n \"x\"\n", "a,a\n", "a,\n"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn semicolon() {
    let job = Job("semicolon");
    job.example(EXAMPLE);
    job.writes(&[&["a;b"], &["x\n\"y\""], &[""]], "\"a;b\"\n\"x\n\"\"y\"\"\"\n\"\"\n");
    job.writes(NO_ROWS, "\"a\";\"b-2\"\n");
    job.reads("a;\"b\"\r\n1;2\r\n\"3\";", AB);
    job.reads("a\n1,5\n", &[&["a"], &["1,5"]]);
    job.refuses(&["a;b\n1\n", "a\n\"x\n", "a\n\"x\" \n", "a\nx\"\n"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn tsv() {
    let job = Job("tsv");
    job.example(EXAMPLE);
    job.writes(HARD, "a\tb-2\n edge \ttwo\\nlines\na\\\\b\\tc\tx|y, \"z\"; 'q' & <i>\n\t=é日🙂#\nnull\t007\n");
    job.writes(&[&["a"], &[""], &[""]], "a\n\n\n");
    job.reads("a\tb\r\n1\t2\r\n3\t\r\n", AB);
    job.refuses(&["a\tb\n1\n", "a\n\\x\n", "a\n\\\n", "a\n\\\"\n", "a\ta\n1\t2\n"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn ascii() {
    let job = Job("ascii");
    job.example(EXAMPLE);
    job.writes(&[&["a", "b"], &["x\ny", "\t"], &["", ""]], "a\u{1f}b\u{1e}x\ny\u{1f}\t\u{1e}\u{1f}\u{1e}");
    job.writes(NO_ROWS, "a\u{1f}b-2\u{1e}");
    job.refuses(&["a\u{1f}b", "a\u{1e}x", "a\u{1e}x\u{1e}\n", "a\u{1f}b\u{1e}x\u{1e}", "\u{1e}"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn transposed() {
    let job = Job("transposed");
    job.example(EXAMPLE);
    job.writes(HARD, "a\t edge \ta\\\\b\\tc\t\tnull\nb-2\ttwo\\nlines\tx|y, \"z\"; 'q' & <i>\t=é日🙂#\t007\n");
    job.writes(NO_ROWS, "a\nb-2\n");
    job.reads("a\t1\t3\r\nb\t2\t", AB);
    job.refuses(&["a\t1\nb\n", "a\t\\x\n", "a\t1\n\n", "a\na\n"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn ditto() {
    let job = Job("ditto");
    job.example(REPEATED);
    job.writes(
        &[&["x", "y"], &["x", "\""], &["x", "\""], &["\"", "a\\"], &["\"", ""], &["", ""]],
        "x\ty\nx\t\\\"\n\"\t\"\n\\\"\ta\\\\\n\"\t\n\t\n",
    );
    job.writes(NO_ROWS, "a\tb-2\n");
    job.reads("a\n1\n\"\n\"\n\\\"\n", &[&["a"], &["1"], &["1"], &["1"], &["\""]]);
    job.reads("a\n\n\"\nx\\\"y\n", &[&["a"], &[""], &[""], &["x\"y"]]);
    job.refuses(&["a\n\"\n", "\"\n", "a\nx\n\"\t\"\n", "a\n\\x\n"]);
    job.comes_back(&["a", "\"", "\\", "\t"]);
}

#[test]
fn runs() {
    let job = Job("runs");
    job.example(REPEATED);
    job.writes(&[&["a", "b"], &["", "2*x"], &["", "2*x"], &["\t", "2*y"]], "a\t2*\t1*\\t\nb\t2*2*x\t1*2*y\n");
    job.writes(NO_ROWS, "a\nb-2\n");
    job.reads("a\t1*x\t2*x\nb\t3*\n", &[&["a", "b"], &["x", ""], &["x", ""], &["x", ""]]);
    job.refuses(&[
        "a\t0*x\n",
        "a\t02*x\n",
        "a\tx\n",
        "a\t*x\n",
        "a\t+1*x\n",
        "a\t-1*x\n",
        "a\t1*x\nb\t2*x\n",
        "a\t1000001*x\n",
        "a\t99999999999999999999999*x\n",
        "a\t18446744073709551615*x\t2*y\n",
        "a\t1*\\x\n",
    ]);
    job.comes_back(&["", "a", "*", "2*", "\t"]);
}

#[test]
fn dictionary() {
    let job = Job("dictionary");
    job.example(EXAMPLE);
    job.writes(&[&["a", "b"], &["b", "a"], &["x\ny", ""], &["", "b"]], "4\na\nb\nx\\ny\n\n0 1\n1 0\n2 3\n3 1\n");
    job.writes(NO_ROWS, "2\na\nb-2\n0 1\n");
    job.reads("5\n2\nunused\nb\r\na\n1\n3 2\n4 0\n4 4\n", &[&["a", "b"], &["1", "2"], &["1", "1"]]);
    job.refuses(&[
        "1\na\n0\n1\n",
        "1\na\n",
        "2\na\n0\n",
        "x\na\n0\n",
        "1\na\n0 \n",
        "1\na\n0\n00\n",
        "2\na\nb\n0 1\n0  1\n",
        "1\n\\x\n0\n",
        "99999999999999999999999\na\n0\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn json_objects() {
    let job = Job("json-objects");
    job.example(EXAMPLE);
    job.writes(
        HARD,
        "[\n  {\"a\": \" edge \", \"b-2\": \"two\\nlines\"},\n  \
         {\"a\": \"a\\\\b\\tc\", \"b-2\": \"x|y, \\\"z\\\"; 'q' & <i>\"},\n  \
         {\"a\": \"\", \"b-2\": \"=é日🙂#\"},\n  {\"a\": \"null\", \"b-2\": \"007\"}\n]\n",
    );
    job.is_by_name();
    job.reads(
        " [ {\"a\":1,\"b\" : \"\\u00e9\\ud83d\\ude42\\/\"}\r\n,{ \"b\":null, \"a\":-1.50e+3 },{\"a\":true,\"b\":false}]",
        &[&["a", "b"], &["1", "é🙂/"], &["-1.50e+3", ""], &["true", "false"]],
    );
    job.refuses(&[
        "[]",
        "{\"a\":1}",
        "[{\"a\":1},]",
        "[{\"a\":1,}]",
        "[{\"a\":1}{\"a\":2}]",
        "[{\"a\":1},{\"b\":1}]",
        "[{\"a\":1},{\"a\":1,\"b\":1}]",
        "[{\"a\":1,\"b\":2},{\"a\":1,\"a\":1}]",
        "[{\"a\":1,\"a\":2}]",
        "[{\"a\":[1]}]",
        "[{\"a\":{}}]",
        "[{\"a\":01}]",
        "[{\"a\":1.}]",
        "[{\"a\":nul}]",
        "[{\"a\":\"\\x\"}]",
        "[{\"a\":\"\\ud83d\"}]",
        "[{\"a\":\"\\u12\"}]",
        "[{\"a\":\"x\ny\"}]",
        "[{\"a\":1}] x",
        "[{\"a\":1}",
        "[{}]",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn json_rows() {
    let job = Job("json-rows");
    job.example(EXAMPLE);
    job.writes(NO_ROWS, "[\n  [\"a\", \"b-2\"]\n]\n");
    job.writes(&[&["ü\"x"], &["\\\n"]], "[\n  [\"ü\\\"x\"],\n  [\"\\\\\\n\"]\n]\n");
    job.reads("[[\"a\",\"b\"],[1,2] , [\"3\",null]]", AB);
    job.refuses(&[
        "[]",
        "[[]]",
        "[[1],[2]]",
        "[[\"a\"],[]]",
        "[[\"a\"],[1,2]]",
        "[[\"a\"],[[1]]]",
        "[[\"a\"],]",
        "[\"a\"]",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn json_columns() {
    let job = Job("json-columns");
    job.example(EXAMPLE);
    job.writes(NO_ROWS, "{\n  \"a\": [],\n  \"b-2\": []\n}\n");
    job.writes(&[&["x: y"], &["\t"]], "{\n  \"x: y\": [\"\\t\"]\n}\n");
    job.reads("{\"a\":[1,3],\n\"b\":[ 2 , null ]}", AB);
    job.refuses(&[
        "{}",
        "{\"a\":[1],\"b\":[]}",
        "{\"a\":1}",
        "{\"a\":[1],\"a\":[1]}",
        "{\"a\":[1,]}",
        "{\"a\":[1]",
        "[]",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn json_table() {
    let job = Job("json-table");
    job.example(EXAMPLE);
    job.writes(NO_ROWS, "{\"columns\": [\"a\", \"b-2\"], \"rows\": []}\n");
    job.reads("{ \"rows\":[[1,2],[\"3\",null]],\n\"columns\":[\"a\",\"b\"] }", AB);
    job.refuses(&[
        "{\"columns\": [\"a\"]}",
        "{\"rows\": []}",
        "{}",
        "{\"columns\": [\"a\"], \"rows\": [], \"rows\": []}",
        "{\"columns\": [\"a\"], \"rows\": [], \"more\": []}",
        "{\"columns\": [1], \"rows\": []}",
        "{\"columns\": [\"a\"], \"rows\": [[]]}",
        "{\"columns\": [\"a\"], \"rows\": [1]}",
        "{\"columns\": [\"a\"], \"rows\": [],}",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn ndjson() {
    let job = Job("ndjson");
    job.example(EXAMPLE);
    job.writes(&[&["a b"], &["{\n}"], &[""]], "{\"a b\":\"{\\n}\"}\n{\"a b\":\"\"}\n");
    job.is_by_name();
    job.reads("\n{\"a\": 1, \"b\": 2}\r\n  \n{\"b\": null, \"a\": \"3\"}\n\n", AB);
    job.refuses(&[
        "\n",
        "{\"a\":1} {\"a\":2}\n",
        "{\"a\":\n1}\n",
        "{\"a\":1}\n{\"b\":1}\n",
        "[{\"a\":1}]\n",
        "{\"a\":1},\n{\"a\":2}\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn toml() {
    let job = Job("toml");
    job.example(EXAMPLE);
    job.writes(
        &[&["a_1", "b.c", "d e"], &["x", "\\\n", "#"]],
        "[[row]]\na_1 = \"x\"\n\"b.c\" = \"\\\\\\n\"\n\"d e\" = \"#\"\n",
    );
    job.is_by_name();
    job.reads("# a table\n\n  [[row]] \r\na=1\n \"b\"   =  2\n[[row]]\n\n#\nb = \"\"\na = \"3\"\n", AB);
    job.reads("[[row]]\na = -1.5e+3\n", &[&["a"], &["-1.5e+3"]]);
    job.refuses(&[
        "a = 1\n",
        "[[row]]\n",
        "[[row]]\na = 1 # one\n",
        "[[row]]\na = \n",
        "[[row]]\na\n",
        "[[row]]\nb.c = 1\n",
        "[[row]]\na = \"x\n",
        "[row]\na = 1\n",
        "[[row]]\na = 1\n[[row]]\nb = 1\n",
        "[[row]]\na = 1\na = 2\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn yaml() {
    let job = Job("yaml");
    job.example(EXAMPLE);
    job.writes(&[&["a: b"], &["- x\n"], &["#"]], "- \"a: b\": \"- x\\n\"\n- \"a: b\": \"#\"\n");
    job.is_by_name();
    job.reads("# all of it\n- a: 1\n  \"b\": 2  \n\n- b:\n  a: \"3\"\n", AB);
    job.reads("- a: x: \"y\" # z\n", &[&["a"], &["x: \"y\" # z"]]);
    job.refuses(&[
        "a: 1\n",
        "  a: 1\n",
        "- a: 1\n b: 2\n",
        "- a: 1\n   b: 2\n",
        "- a: \"x\" y\n",
        "- a:1\n",
        "- a b: 1\n",
        "- a\n",
        "#\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn ini() {
    let job = Job("ini");
    job.example(EXAMPLE);
    job.writes(
        &[&["a b", "c"], &[" x ", "  "], &[" ", "a=b;\n"], &["   ", "\\s"]],
        "[1]\na b = \\sx\\s\nc = \\s\\s\n\n[2]\na b = \\s\nc = a=b;\\n\n\n[3]\na b = \\s \\s\nc = \\\\s\n",
    );
    job.is_by_name();
    job.cannot_write(&[
        &[&["a=b"], &["x"]],
        &[&["[a"], &["x"]],
        &[&[";a"], &["x"]],
        &[&["#a"], &["x"]],
        &[&[" a"], &["x"]],
    ]);
    job.reads("; hello\n\n[1]\na=1\n  b   =   2  \n[2]\n# more\nb =\na = 3\n", AB);
    job.refuses(&[
        "a = 1\n",
        "[2]\na = 1\n",
        "[1]\na = 1\n[1]\na = 1\n",
        "[01]\na = 1\n",
        "[1\na = 1\n",
        "[1]\na\n",
        "[1]\n",
        "[1]\na = \\x\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn properties() {
    let job = Job("properties");
    job.example(EXAMPLE);
    job.writes(&[&["a b=c:d#", "."], &["  x=:# ", "\\\n"]], "1.a\\ b\\=c\\:d#=\\  x=:# \n1..=\\\\\\n\n");
    job.is_by_name();
    job.reads("# numbers\n2.b=\n1.a=1\n\n1.b=2\n2.a=3\n", AB);
    job.reads("1.a\\#=\\=\\:\\#\\ =\n", &[&["a#"], &["=:# ="]]);
    job.refuses(&[
        "a=1\n",
        "1.a\n",
        "1.a\\=1\n",
        "2.a=1\n",
        "1.a=1\n3.a=1\n",
        "0.a=1\n1.a=1\n",
        "01.a=1\n",
        "1.a=1\n1.a=2\n",
        "1.a=\\x\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn blocks() {
    let job = Job("blocks");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "b c"], &[" x ", "one\n\n two\n"], &["\n", ""], &["a: b", "\t"]],
        "a:  x \nb c: one\n \n  two\n \n\na: \n \nb c:\n\na: a: b\nb c: \t\n",
    );
    job.is_by_name();
    job.cannot_write(&[&[&["a:b"], &["x"]], &[&["a "], &["x"]]]);
    job.reads("\n\na:1\nb: 2\n\n\n\nb:\na: 3\n\n\n", AB);
    job.refuses(&["a\n", " x\n", "a: 1\n\n x\n", "a: 1\n\nb: 1\n", "a: 1\na: 2\n", "\n"]);
    job.comes_back(&ANYTHING);
}

#[test]
fn vertical() {
    let job = Job("vertical");
    job.example(EXAMPLE);
    job.writes(
        &[&["é", "long one"], &[" x\n", "*** 1 ***"], &["", ": "]],
        "*** 1 ***\n       é:  x\\n\nlong one: *** 1 ***\n*** 2 ***\n       é: \nlong one: : \n",
    );
    job.is_by_name();
    job.cannot_write(&[&[&["a:"], &["x"]], &[&[" a"], &["x"]]]);
    job.reads("*** 1 ***\na: 1\n    b: 2\r\n*** 2 ***\n b: \n a: 3\n", AB);
    job.refuses(&[
        "a: 1\n",
        "*** 2 ***\na: 1\n",
        "*** 1 ***\na\n",
        "*** 1 ***\na: \\x\n",
        "*** 1 ***\n",
        "*** 1 ***\na: 1\n*** 3 ***\na: 1\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn logfmt() {
    let job = Job("logfmt");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "b\\"], &["x=y", "a\\b"], &["\n", "é'|"], &["", ""]],
        "a=\"x=y\" b\\=\"a\\\\b\"\na=\"\\n\" b\\=é'|\na= b\\=\n",
    );
    job.is_by_name();
    job.cannot_write(&[&[&["a b"], &["x"]], &[&["a=b"], &["x"]], &[&["a\"b"], &["x"]]]);
    job.reads("  a=1   b=\"2\" \r\nb=\"\" a=3", AB);
    job.refuses(&[
        "a=x\"y\n",
        "a=x=y\n",
        "a=\"x\"y\n",
        "a=\"x\n",
        "a\n",
        "a=1 b\n",
        "a=1\n\na=2\n",
        "=1\n",
        "a=1 a=2\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn query() {
    let job = Job("query");
    job.example(EXAMPLE);
    job.writes(
        HARD,
        "a=+edge+&b-2=two%0Alines\na=a%5Cb%09c&b-2=x%7Cy%2C+%22z%22%3B+%27q%27+%26+%3Ci%3E\n\
         a=&b-2=%3D%C3%A9%E6%97%A5%F0%9F%99%82%23\na=null&b-2=007\n",
    );
    job.writes(&[&["a b&"], &["-._~+"]], "a+b%26=-._~%2B\n");
    job.is_by_name();
    job.reads("a=%31&b=2\r\nb=&a=3", AB);
    job.reads("a=%c3%A9é/\n", &[&["a"], &["éé/"]]);
    job.refuses(&[
        "a\n",
        "a=1=2\n",
        "a=%4\n",
        "a=%zz\n",
        "a=%+4\n",
        "a=%C3\n",
        "a=x y\n",
        "a=1&\n",
        "a=1\nb=1\n",
        "a=%00\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn sql() {
    let job = Job("sql");
    job.example(EXAMPLE);
    job.writes(
        &[&["a\"b", "c"], &["it's", "x\n);\\"], &["", "''"]],
        "INSERT INTO rows (\"a\"\"b\", \"c\") VALUES ('it''s', 'x\n);\\');\n\
         INSERT INTO rows (\"a\"\"b\", \"c\") VALUES ('', '''''');\n",
    );
    job.is_by_name();
    job.reads("insert into \"my table\"(a,\n\"b\")values( 1 ,'2'),(3,null) ; ", AB);
    job.reads("INSERT INTO t (a, b) VALUES (1, 2);INSERT INTO t (b, a) VALUES (NULL, '3');", AB);
    job.refuses(&[
        "INSERT INTO t (a) VALUES (1)",
        "INSERT INTO t (a) VALUES (1, 2);",
        "INSERT INTO t (a) VALUES ();",
        "INSERT INTO t (a) VALUES ('x);",
        "INSERT INTO t (a) VALUES;",
        "INSERT INTO t VALUES (1);",
        "INSERT t (a) VALUES (1);",
        "SELECT 1;",
        "INSERT INTO t (a) VALUES (1),;",
        "INSERT INTO t (a) VALUES (1);INSERT INTO t (b) VALUES (1);",
        "INSERT INTO t (a) VALUES (\"x\");",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn sexpr() {
    let job = Job("sexpr");
    job.example(EXAMPLE);
    job.writes(NO_ROWS, "(table\n  (columns \"a\" \"b-2\"))\n");
    job.writes(&[&["(a)"], &[";\\\n"]], "(table\n  (columns \"(a)\")\n  (row \";\\\\\\n\"))\n");
    job.reads("; all\n( table (columns a b) ; names\n(row 1 \"2\")(row \"3\"\"\") ) ;end", AB);
    job.refuses(&[
        "(table (row 1))",
        "(table)",
        "(table (columns a) (row 1 2))",
        "(table (columns a) (row 1)",
        "(table (columns a) (row 1)))",
        "(table (columns a) (columns b))",
        "(table (columns a) row)",
        "(tables (columns a))",
        "(table (columns 'a))",
        "(table (columns))",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn python() {
    let job = Job("python");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "b"], &["it's", "'\""], &["\n\t", "\\"], &["", "é"]],
        "[\n    ('a', 'b'),\n    (\"it's\", '\\'\"'),\n    ('\\n\\t', '\\\\'),\n    ('', 'é'),\n]\n",
    );
    job.writes(&[&["a"], &["x"]], "[\n    ('a',),\n    ('x',),\n]\n");
    job.reads("[(\"a\",'b'),\n( '1' , \"2\", ),('3','')]", AB);
    job.reads("[('a',),('\\\"\\'',)]", &[&["a"], &["\"'"]]);
    job.refuses(&[
        "[]",
        "[('a')]",
        "[('a',) ('b',)]",
        "[('a',),,]",
        "[('a',),(1,)]",
        "[('a',),()]",
        "[('a' 'b')]",
        "[('a\",)]",
        "[('a',)",
        "[('\\x',)]",
        "[(,)]",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn edn() {
    let job = Job("edn");
    job.example(EXAMPLE);
    job.writes(&[&["a b"], &["}\\"], &["\t"]], "[{\"a b\" \"}\\\\\"}\n {\"a b\" \"\\t\"}]\n");
    job.is_by_name();
    job.reads("; rows\n,[ {:a 1,,\"b\" 2} ; one\n{\"b\" nil :a \"3\"},]\n", AB);
    job.refuses(&[
        "[]",
        "[{}]",
        "[{:a}]",
        "[{a 1}]",
        "[{:a 1} {:b 1}]",
        "[{:a 1 :a 2}]",
        "{:a 1}",
        "[{:a 1}",
        "[{:a [1]}]",
        "[{:a 1}] 2",
        "[{: 1}]",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn netstring() {
    let job = Job("netstring");
    job.example(EXAMPLE);
    job.writes(&[&["é"], &[""], &["1:a,\n"], &["🙂"]], "5:2:é,,\n3:0:,,\n8:5:1:a,\n,,\n7:4:🙂,,\n");
    job.writes(NO_ROWS, "10:1:a,3:b-2,,\n");
    job.refuses(&[
        "4:1:a,\n",
        "4:1:a,,4:1:b,,\n",
        "04:1:a,,\n",
        "4:1:a,,\n\n",
        "5:1:a,,\n",
        "4:2:a,,\n",
        "4:1:é,,\n",
        "4 1:a,,\n",
        "99999999999999999999:a,\n",
        "4:1:a,,\n0:,\n",
        "4:1:a,,\r\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn bencode() {
    let job = Job("bencode");
    job.example(EXAMPLE);
    job.writes(&[&["é"], &[""], &["e1:"]], "ll2:éel0:el3:e1:ee\n");
    job.writes(NO_ROWS, "ll1:a3:b-2ee\n");
    job.reads("ll1:a1:beli1e1:2eli3e0:ee", AB);
    job.reads("ll1:aeli-20eeli0eee", &[&["a"], &["-20"], &["0"]]);
    job.refuses(&[
        "le",
        "ll1:ae",
        "ll1:aee x",
        "ll1:aeli03eee",
        "ll1:aeli-0eee",
        "ll1:aelieee",
        "ll1:aeli1.5eee",
        "ll01:aee",
        "ll2:ae",
        "l1:ae",
        "ll1:aelee",
        "d1:a1:be",
        "ll1:aelli1eeee",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn base64() {
    let job = Job("base64");
    job.example(EXAMPLE);
    job.writes(&[&["a", "b"], &["é日", "\n"], &["", "~~~>>>???"]], "YQ==.Yg==\nw6nml6U=.Cg==\n.fn5+Pj4+Pz8/\n");
    job.reads("YQ.Yg==\r\nMQ.Mg\r\nMw.", AB);
    job.refuses(&[
        "YQ=\n",
        "YQ===\n",
        "Y\n",
        "YQ==YQ==\n",
        "YR==\n",
        "YQ==\n/w==\n",
        "Y Q=\n",
        "YQ-_\n",
        "YQ==.Yg==\nMQ==\n",
        "YWFh=\n",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn html() {
    let job = Job("html");
    job.example(EXAMPLE);
    job.writes(
        HARD,
        "<table>\n  <tr><th>a</th><th>b-2</th></tr>\n  <tr><td> edge </td><td>two<br>lines</td></tr>\n  \
         <tr><td>a\\b\tc</td><td>x|y, \"z\"; 'q' &amp; &lt;i&gt;</td></tr>\n  \
         <tr><td></td><td>=é日🙂#</td></tr>\n  <tr><td>null</td><td>007</td></tr>\n</table>\n",
    );
    job.writes(NO_ROWS, "<table>\n  <tr><th>a</th><th>b-2</th></tr>\n</table>\n");
    job.reads("\n<TABLE><Tr> <TH>a</Th>\r\n<th>b</th></tr><tr><td>1</td>\t<td>2</td></tr><tr><td>3</td><td></td></tr></table> ", AB);
    job.reads(
        "<table><tr><th>a</th></tr><tr><td>&quot;&#39;&#233;&#xE9;&#x1f642;<BR></td></tr></table>",
        &[&["a"], &["\"'éé🙂\n"]],
    );
    job.refuses(&[
        "<table></table>",
        "<table><tr><td>a</td></tr></table>",
        "<table><tr><th>a</th></tr><tr><th>1</th></tr></table>",
        "<table><tr><th>a</th></tr><tr><td>1</td></tr>",
        "<table><tr><th>a</th></tr><tr><td>&eacute;</td></tr></table>",
        "<table><tr><th>a</th></tr><tr><td>a & b</td></tr></table>",
        "<table><tr><th>a</th></tr><tr><td>a < b</td></tr></table>",
        "<table><tr><th>a</th></tr><tr><td><b>1</b></td></tr></table>",
        "<table><tr><th>a</th></tr><tr><td>1\n2</td></tr></table>",
        "<table><tr><th>a</th></tr><tr><td class=\"x\">1</td></tr></table>",
        "<table><tr><th>a</th></tr><tr></tr></table>",
        "<table><tr><th>a</th></tr>x</table>",
        "<table><tr><th>a</th></tr><tr><td>&#xD800;</td></tr></table>",
        "<table><tr><th>a</th></tr></table>x",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn xml() {
    let job = Job("xml");
    job.example(EXAMPLE);
    job.writes(
        &[&["<a> \"&\""], &["x\n\t<&>\"'"], &[""]],
        "<table>\n  <row>\n    <cell name=\"&lt;a&gt; &quot;&amp;&quot;\">x\n\t&lt;&amp;&gt;\"'</cell>\n  </row>\n  \
         <row>\n    <cell name=\"&lt;a&gt; &quot;&amp;&quot;\"/>\n  </row>\n</table>\n",
    );
    job.is_by_name();
    job.reads(
        "<?xml version=\"1.0\"?>\n<!-- a < b --><table ><row><cell name = 'a' >1</cell ><cell\nname=\"b\">2</cell>\
         <!----></row >\n<row><cell name='b' /><cell name='a'>3</cell></row></table>\n",
        AB,
    );
    job.reads("<table><row><cell name='&#97;'>&quot;&apos;&#233;&#xe9;</cell></row></table>", &[&["a"], &["\"'éé"]]);
    job.reads("<table><row><cell name='a'></cell></row></table>", &[&["a"], &[""]]);
    job.refuses(&[
        "<table></table>",
        "<table/>",
        "<table><row></row></table>",
        "<table><row><cell>1</cell></row></table>",
        "<table><row><cell name='a' b='c'>1</cell></row></table>",
        "<table><row><cell name='a'><b>1</b></cell></row></table>",
        "<table><row><cell name='a'>1<!-- x --></cell></row></table>",
        "<table><row><cell name='a'>&nbsp;</cell></row></table>",
        "<table><row><cellname='a'>1</cell></row></table>",
        "<table><row><cell name='a'>1</cell></row>",
        "<table><rows><cell name='a'>1</cell></rows></table>",
        "<table><row>x<cell name='a'>1</cell></row></table>",
        " <?xml version=\"1.0\"?><table><row><cell name='a'>1</cell></row></table>",
        "<table><row><cell name='a'>1</cell></row></table><table/>",
        "<table><row><cell name=\"a'>1</cell></row></table>",
    ]);
    job.comes_back(&ANYTHING);
}

#[test]
fn markdown() {
    let job = Job("markdown");
    job.example(EXAMPLE);
    job.writes(
        &[&["a|b", "c"], &["\\", "\\|"], &["", "---"]],
        "| a\\|b | c |\n|---|---|\n| \\\\ | \\\\\\| |\n|  | --- |\n",
    );
    job.writes(NO_ROWS, "| a | b-2 |\n|---|---|\n");
    job.is_simple();
    job.reads("  |a|   b|\r\n| :-: |-|\n|1|2|  \n| 3 ||\n", AB);
    job.reads("|a|\n|:--|\n|x\\y\\*|\n", &[&["a"], &["x\\y\\*"]]);
    job.refuses(&[
        "| a |\n",
        "| a |\n| b |\n",
        "| a | b |\n|---|\n",
        "| a |\n|---|\n| 1 | 2 |\n",
        "| a |\n|---|\n1 |\n",
        "| a |\n|---|\n| 1\n",
        "| a |\n|---|\n| 1 \\|\n",
        "| a |\n|:|\n",
        "| a |\n|- -|\n",
        "| a |\n|---|\n\n",
    ]);
    job.comes_back(&[&INSIDE[..], &["|"]].concat());
}

#[test]
fn org() {
    let job = Job("org");
    job.example(EXAMPLE);
    job.writes(
        &[&["a|b", "c"], &["\\", "||"], &["", "-"]],
        "| a\\vert{}b | c |\n|---+---|\n| \\ | \\vert{}\\vert{} |\n|  | - |\n",
    );
    job.writes(NO_ROWS, "| a | b-2 |\n|---+---|\n");
    job.is_simple();
    job.cannot_write(&[&[&["a"], &["\\vert{}"]]]);
    job.reads("|-\n  |a|b |\n| 1|  2 |\r\n|---+--|\n|3||\n|----|\n", AB);
    job.refuses(&["|---|\n", "| a |\n| 1 | 2 |\n", "| a |\n| 1\n", "a |\n", "| a |\n\n", "|\n"]);
    job.comes_back(&[&INSIDE[..], &["|"]].concat());
}

#[test]
fn jira() {
    let job = Job("jira");
    job.example(EXAMPLE);
    job.writes(&[&["a|b", "c"], &["\\", "{x}[y]"], &["", ""]], "||a\\|b||c||\n|\\\\|\\{x}\\[y]|\n| | |\n");
    job.writes(NO_ROWS, "||a||b-2||\n");
    job.is_simple();
    job.reads("|| a ||b||\r\n|1 | 2|\n|3||\n", AB);
    job.reads("||a||\n| \\ x\\  |\n|\\}\\y|\n", &[&["a"], &[" x "], &["}y"]]);
    job.refuses(&[
        "|a|\n|1|\n",
        "||a|b||\n",
        "||a||\n1|\n",
        "||a||\n|1\n",
        "||a||\n|1|2|\n",
        "||a||\n|1\\\n",
        "||a||\n|1\\|\n",
        "||a||\n\n",
        "||||\n",
        "||a|| ||\n",
    ]);
    job.comes_back(&[&INSIDE[..], &["|"]].concat());
}

#[test]
fn mediawiki() {
    let job = Job("mediawiki");
    job.example(EXAMPLE);
    job.writes(&[&["a", "b"], &["-", "}"], &["\\", ""]], "{|\n! a !! b\n|-\n| - || }\n|-\n| \\ || \n|}\n");
    job.writes(NO_ROWS, "{|\n! a !! b-2\n|}\n");
    job.is_simple();
    job.cannot_write(&[&[&["a"], &["x|y"]], &[&["a"], &["x!"]], &[&["a!"], &["x"]]]);
    job.reads(" {| \n!a\n! b\n|-  \n|1||2\r\n|-\n| 3\n|\n|}\n", AB);
    job.refuses(&[
        "{|\n|}\n",
        "{|\n! a\n",
        "! a\n|}\n",
        "{| class=\"x\"\n! a\n|}\n",
        "{|\n! a\n|- x\n| 1\n|}\n",
        "{|\n! a\n| 1\n|}\n",
        "{|\n! a\n|-\n|}\n",
        "{|\n! a\n|-\n| 1 | 2\n|}\n",
        "{|\n! a\n|-\n| 1 || 2\n|}\n",
        "{|\n! a\n|-\n1\n|}\n",
        "{|\n! a\n|}\n|}\n",
    ]);
    job.comes_back(&INSIDE);
}

#[test]
fn dokuwiki() {
    let job = Job("dokuwiki");
    job.example(EXAMPLE);
    job.writes(
        &[&["a^", "b"], &["x|y", "50%"], &["|%", "%^"], &["", "\\"]],
        "^ %%a^%% ^ b ^\n| %%x|y%% | 50% |\n| %%|%%% | %%%^%% |\n|  | \\ |\n",
    );
    job.writes(NO_ROWS, "^ a ^ b-2 ^\n");
    job.is_simple();
    job.cannot_write(&[&[&["a"], &["100%%"]], &[&["%%a"], &["x"]]]);
    job.reads("  ^a^%%b%%^\r\n|1|%%2%%  |  \n|3||\n", AB);
    job.refuses(&[
        "| a |\n",
        "^ a ^\n^ 1 ^\n",
        "^ a ^\n| 1\n",
        "^ a ^\n1 |\n",
        "^ a ^\n| 1 | 2 |\n",
        "^ a ^\n| %%1 |\n",
        "^ a ^\n| x%%1%% |\n",
        "^ a ^\n| %%1%%x |\n",
        "^ a ^\n| %% 1%% |\n",
        "^ a | b ^\n",
        "^ a ^\n\n",
    ]);
    job.comes_back(&["a", "x y", "|", "^", "\\", "日", "-", "\""]);
}

#[test]
fn asciidoc() {
    let job = Job("asciidoc");
    job.example(EXAMPLE);
    job.writes(&[&["a|b", "c"], &["\\x", "||"], &["", ""]], "|===\n|a\\|b |c\n\n|\\x |\\|\\|\n| |\n|===\n");
    job.writes(NO_ROWS, "|===\n|a |b-2\n|===\n");
    job.is_simple();
    job.cannot_write(&[&[&["a"], &["x\\"]], &[&["a"], &["x\\|y"]]]);
    job.reads("|===\n| a|b \n\n|1\n|2 |3\r\n\n|\n\n|===\n", AB);
    job.refuses(&[
        "|a\n\n|1\n",
        "|===\n|a\n\n|1\n",
        "|===\n|a |b\n\n|1\n|===\n",
        "|===\n|a\n|1\n|===\n",
        "|===\n|===\n",
        "|===\na\n|===\n",
        "|===\n|a\n\n1\n|===\n",
    ]);
    job.comes_back(&["a", "x y", "|", "日", "-", "\"", "="]);
}

#[test]
fn latex() {
    let job = Job("latex");
    job.example(EXAMPLE);
    job.writes(
        &[&["a_b", "c"], &["\\hline", "50% & $2 #1"], &["{~^}", ""]],
        "\\begin{tabular}{ll}\na\\_b & c \\\\\n\\hline\n\\textbackslash{}hline & 50\\% \\& \\$2 \\#1 \\\\\n\
         \\{\\textasciitilde{}\\textasciicircum{}\\} &  \\\\\n\\end{tabular}\n",
    );
    job.writes(NO_ROWS, "\\begin{tabular}{ll}\na & b-2 \\\\\n\\hline\n\\end{tabular}\n");
    job.is_simple();
    job.reads("\n  \\begin{tabular}{cr}\n\\hline\n a&b\\\\\n\n1 & 2 \\\\ \r\n\\hline\n3&\\\\\n\\end{tabular}\n\n", AB);
    job.refuses(&[
        "a & b \\\\\n",
        "\\begin{tabular}{l}\na & b \\\\\n\\end{tabular}\n",
        "\\begin{tabular}{l|l}\na & b \\\\\n\\end{tabular}\n",
        "\\begin{tabular}{l}\na\n\\end{tabular}\n",
        "\\begin{tabular}{l}\na \\\\\n",
        "\\begin{tabular}{l}\na \\\\\n50% \\\\\n\\end{tabular}\n",
        "\\begin{tabular}{l}\na \\\\\n\\textbf{x} \\\\\n\\end{tabular}\n",
        "\\begin{tabular}{l}\na \\\\\n1 & 2 \\\\\n\\end{tabular}\n",
        "\\begin{tabular}{l}\n\\hline\n\\end{tabular}\n",
        "\\begin{tabular}{l}\na \\\\\nx_y \\\\\n\\end{tabular}\n",
    ]);
    job.comes_back(&[&INSIDE[..], &["|", "^", "$", "_"]].concat());
}

#[test]
fn rst() {
    let job = Job("rst");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "é日"], &["x|y", "+"], &["", "-"]],
        "+-----+----+\n| a   | é日 |\n+=====+====+\n| x|y | +  |\n+-----+----+\n|     | -  |\n+-----+----+\n",
    );
    job.writes(NO_ROWS, "+---+-----+\n| a | b-2 |\n+===+=====+\n");
    job.is_simple();
    job.reads("+-----+-+\r\n|  a  |b|\r\n+=====+=+\r\n|1    |2|\r\n+-----+-+\r\n|    3| |\r\n+-----+-+", AB);
    job.refuses(&[
        "+---+\n| a |\n+---+\n",
        "+---+\n| a |\n+===+\n| 1 |\n",
        "+---+\n| a |\n+===+\n| 1 |\n| 2 |\n+---+\n",
        "+---+\n| a |\n+===+\n| 1 |\n+===+\n",
        "+---+\n| a |\n+===+\n| 12 |\n+---+\n",
        "+---+\n| a |\n+===+\n| 1 |\n+-+-+\n",
        "+---+---+\n| a | b |\n+===+===+\n| 1   2 |\n+---+---+\n",
        "+---+\n| a |\n",
        "a\n",
        "\n",
    ]);
    job.comes_back(&[&INSIDE[..], &["|", "+"]].concat());
}

#[test]
fn box_drawing() {
    let job = Job("box-drawing");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "é日"], &["x|y", "─"], &["", ""]],
        "┌─────┬────┐\n│ a   │ é日 │\n├─────┼────┤\n│ x|y │ ─  │\n│     │    │\n└─────┴────┘\n",
    );
    job.writes(NO_ROWS, "┌───┬─────┐\n│ a │ b-2 │\n├───┼─────┤\n└───┴─────┘\n");
    job.is_simple();
    job.cannot_write(&[&[&["a"], &["x│y"]]]);
    job.reads("┌───┬─┐\r\n│ a │b│\r\n├───┼─┤\r\n│1  │2│\r\n│  3│ │\r\n└───┴─┘", AB);
    job.refuses(&[
        "┌───┐\n│ a │\n├───┤\n",
        "┌───┐\n│ a │\n└───┘\n",
        "┌───┐\n│ a │\n├───┤\n│ 12 │\n└───┘\n",
        "┌───┬───┐\n│ a │ b │\n├───┼───┤\n│ 1   2 │\n└───┴───┘\n",
        "┌───┬───┐\n│ a │ b │\n├───┴───┤\n└───┴───┘\n",
        "┌───┐\n│ a │\n├───┤\n| 1 |\n└───┘\n",
        "┌┐\n││\n├┤\n└┘\n",
        "a\n",
    ]);
    job.comes_back(&[&INSIDE[..], &["|"]].concat());
}

#[test]
fn fixed() {
    let job = Job("fixed");
    job.example(EXAMPLE);
    job.writes(
        &[&["a", "é日", "c"], &["x y", "", ""], &["", "", ""], &["", "1", "2"]],
        "3 2 1\na   é日 c\nx y\n\n    1  2\n",
    );
    job.writes(NO_ROWS, "1 3\na b-2\n");
    job.is_simple();
    job.reads("3 2\r\na    b   \r\n 1  2\n  3", AB);
    job.refuses(&[
        "a b\n1 2\n",
        "1\n",
        "0 1\n  a\n",
        "1  1\na b\n",
        "01 1\na b\n",
        "1 1\na b\n12\n",
        "1 1\na b\n1 23\n",
        "1 1\na b\n1 2 3\n",
        "10001\na\n",
        "99999999999999999999999\na\n",
        "-1\na\n",
    ]);
    job.comes_back(&INSIDE);
}

/// What everybody shares stays as it is.
#[test]
fn shared() {
    let job = Job("pipe");
    job.writes(HARD, "a|b-2\n edge |two\\nlines\na\\\\b\\tc|x\\|y, \"z\"; 'q' & <i>\n|=é日🙂#\nnull|007\n");
    job.refuses(&["a|b\n1\n", "a\\x\n", "a|a\n"]);
    job.comes_back(&ANYTHING);
}
