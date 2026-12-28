import tempfile
import unittest
from pathlib import Path

from tests.helpers import make_database
from wildledger import demo
from wildledger.app import App
from wildledger.cards import CardDatabase


class DemoTest(unittest.TestCase):
    def test_demo_holds_only_invented_data(self):
        db = CardDatabase(make_database())
        demo.SETS["AAA"] = 1.0
        try:
            logs, data = demo.make_demo(db.cards, Path(tempfile.mkdtemp()))
        finally:
            del demo.SETS["AAA"]
        summary = App(db, logs, data).summary()
        self.assertEqual(summary["wildcards"]["rare"], 4)
        self.assertGreater(summary["total"], 0)


if __name__ == "__main__":
    unittest.main()
