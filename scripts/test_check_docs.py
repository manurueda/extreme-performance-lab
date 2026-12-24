"""python3 -m unittest scripts/test_check_docs.py"""

import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_docs


class Documents(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.folder.name).resolve()

    def tearDown(self):
        self.folder.cleanup()

    def problems(self, building=False, **files):
        paths = []
        for name, text in files.items():
            path = self.root / (name.replace("__", "/") + ".md")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
            paths.append(path)
        return check_docs.check(self.root, paths, building)

    def test_links_that_lead_somewhere(self):
        text = "[a](docs/b.md) [a](docs/b.md#two-words) [a](#here) [a](https://example.com/x) <a href='docs'>x</a>\n# Here"
        self.assertEqual(self.problems(a=text, docs__b="# Two words\n[up](../a.md#here) [root](/a.md)"), [])

    def test_links_that_do_not(self):
        found = self.problems(
            a="[x](no.md)\n[x](b.md#three)\n[![p](no.png)](b.md)\n[r]: gone.md\n[x](../../outside.md)\n[`c`](no.rs)",
            b="# Two",
        )
        self.assertEqual([line.split(": ")[0] for line in found], ["a.md:1", "a.md:2", "a.md:3", "a.md:4", "a.md:5", "a.md:6"])

    def test_what_is_code_is_not_a_link(self):
        self.assertEqual(self.problems(a="`[x](no.md)`\n```md\n[x](no.md)\n# Not a heading\n```\n~~~\n[x](no.md)\n~~~"), [])
        self.assertEqual(len(self.problems(a="```\n# Code\n```\n[x](#code)")), 1)

    def test_headings_are_called_as_github_does(self):
        for heading, name in {
            "What `cc-sim` is: a list, and more!": "what-cc-sim-is-a-list-and-more",
            "The [parts](x.md)": "the-parts",
            "Año 2 — ¿qué?": "año-2--qué",
            "snake_case": "snake_case",
        }.items():
            self.assertEqual(check_docs.slug(heading), name)
        self.assertEqual(self.problems(a="# Two\n## Two\n[x](#two-1)"), [])

    def test_metrics_are_in_the_list(self):
        listed = "| `tvc_ms` | `cc_lab_requests_total` |"
        self.assertEqual(self.problems(docs__metrics=listed, a='`tvc_ms`, `cc_lab_requests_total{a="b"}`, `timeout_s`'), [])
        found = self.problems(docs__metrics=listed, a="`tvc_s_ms` and `cc_lab_nothing`", crates__x__README="`own_ms`")
        self.assertEqual(len(found), 2, found)
        self.assertEqual(self.problems(docs__metrics=listed, a="`own_ms`", crates__x__README="`own_ms`"), [])

    def test_the_numbers_that_the_rust_writes_are_explained(self):
        def source(crate, text, readme=""):
            (self.root / "crates" / crate / "src").mkdir(parents=True)
            (self.root / "crates" / crate / "src/lib.rs").write_text(text, encoding="utf-8")
            (self.root / "crates" / crate / "README.md").write_text(readme, encoding="utf-8")

        self.problems(docs__metrics="`wall_ms`, `faults`")
        source(
            "cc-bench",
            'measure.sample("wall_ms", Unit::Ms, 1.0);\nmeasure.sample("page_faults", Unit::Count, 1.0);\n'
            'put("faults", x);\nput("model", json!(x));\nfor (name, value) in [("user_ms", 1)] {}\n'
            'found.insert("late_ms".to_owned(), 1);\nusage["input_tokens"]; read("other_ms");\n'
            'let word = match phase { Phase::Build => "build_ms", };\n'
            'const ENDED: &str = "ended_at";\nfound.metric(ENDED, 1.0);\nfound.metric(&name, 1.0);\n'
            '#[cfg(test)]\nmod tests {\n    put("made_up_ms", 1);\n}\n',
            "`page_faults`, `user_ms`",
        )
        source("cc-disk", 'one.sample(\n    "own_ms", Unit::Ms, 1.0);\none.sample("two_ms", Unit::Ms, 1.0);', "`own_ms`")
        source("cc-audit", 'put("files", 1); [("size_bytes", 1)]')
        found = [line.split("` ")[0] for line in check_docs.unlisted(self.root)]
        self.assertEqual(
            found,
            [
                "crates/cc-bench/src/lib.rs:2: `page_faults",
                "crates/cc-bench/src/lib.rs:5: `user_ms",
                "crates/cc-bench/src/lib.rs:6: `late_ms",
                "crates/cc-bench/src/lib.rs:8: `build_ms",
                "crates/cc-bench/src/lib.rs:10: `ended_at",
                "crates/cc-disk/src/lib.rs:3: `two_ms",
            ],
        )

    def test_a_part_that_is_announced_can_be_missing_while_building(self):
        architecture = "| [`cc-new`](../crates/cc-new) | x |\n[y](../crates/cc-typo)"
        self.assertEqual(len(self.problems(docs__architecture=architecture)), 2)
        self.assertEqual(len(self.problems(building=True, docs__architecture=architecture)), 1)
        self.assertEqual(self.problems(building=True, docs__architecture=architecture.split("\n")[0], a="`its_ms`"), [])


if __name__ == "__main__":
    unittest.main()
