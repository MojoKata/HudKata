"""requirements.py's reading of a test's first doc line: the R ids before its colon name the items
it shows, and A ids (the architecture it relies on) may stand among them, counting for none."""

import unittest

import requirements


def a_test(*doc):
    """A test's lines: its doc comment `doc`, then its attribute and function."""
    return [*doc, "#[test]", "fn it() {}"]


class LineIds(unittest.TestCase):
    def test_r_ids_alone(self):
        self.assertEqual(requirements.line_ids("/// R4.6: reversing goes back."), ["R4.6"])
        self.assertEqual(requirements.line_ids("    /// R4.2, R4.4: ..."), ["R4.2", "R4.4"])
        self.assertEqual(requirements.line_ids("/// R6.4.1: ..."), ["R6.4.1"])

    def test_r_then_a(self):
        self.assertEqual(requirements.line_ids("/// R5.2, A4.1: an only window is parked."), ["R5.2"])

    def test_a_then_r(self):
        self.assertEqual(requirements.line_ids("    /// A4.1, R10.7: the tent adds up to 1."), ["R10.7"])

    def test_a_alone_names_nothing(self):
        self.assertEqual(requirements.line_ids("/// A2.1: the report keeps the last keys."), [])
        self.assertEqual(requirements.line_ids("/// A2.11, A3.7: ..."), [])

    def test_several_of_each(self):
        self.assertEqual(requirements.line_ids("/// R2.7, A4.1, R7.3, A2.8,A3.7 ,R10.1 : ..."),
                         ["R2.7", "R7.3", "R10.1"])

    def test_lines_that_name_nothing(self):
        for row in ("/// The window is parked: R5.2.", "// R5.2: a plain comment.",
                    "/// R5.2 parks the window.", "/// R5.2, B4.1: ...", "/// R5: ...",
                    "/// A4: ...", "let r = \"R5.2: \";", ""):
            self.assertEqual(requirements.line_ids(row), [], row)


class NamedIn(unittest.TestCase):
    def test_each_r_id_with_its_line(self):
        rows = ["use super::*;", "", *a_test("/// R5.2, A4.1: parked.", "/// More words."),
                *a_test("/// A4.1, R7.3, R2.7: back.")]
        self.assertEqual(requirements.named_in(rows), [("R5.2", 3), ("R7.3", 7), ("R2.7", 7)])

    def test_a_alone_names_nothing(self):
        self.assertEqual(requirements.named_in(a_test("/// A2.1: the report.")), [])

    def test_only_a_tests_first_doc_line(self):
        # not its first line: a line before it is doc comment too
        self.assertEqual(requirements.named_in(a_test("/// Parks it.", "/// R5.2, A4.1: ...")), [])
        # not a test's: what follows the doc comment isn't a test's attribute
        self.assertEqual(requirements.named_in(
            ["/// R5.2, A4.1: parks it.", "fn park() {}", "#[test]", "fn it() {}"]), [])
        self.assertEqual(requirements.named_in(["/// R5.2: at the end of the file."]), [])

    def test_an_a_id_is_never_reported_as_no_requirements(self):
        # named() keeps R ids only, so main()'s check of ids no requirement has never sees an A id
        self.assertTrue(all(found.startswith("R") for found in requirements.named()))


if __name__ == "__main__":
    unittest.main()
