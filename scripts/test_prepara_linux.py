import json
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
tool = runpy.run_path(str(ROOT / "scripts/windows/prepara_tu_linux.py"))


class PrepareTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        api = self.api = runpy.run_path(str(ROOT / "src/rootfs/bin/ultra-bibliotecas.py"))
        api.update(HOME=self.base, VOLUMES=self.base / "discos", TARGETS=self.base / "targets",
                   CONFIG=self.base / "bibliotecas.json", CATALOG=self.base / "catalog.json")
        uuid = tool["WINDOWS_ID"]
        self.disk = api["VOLUMES"] / uuid
        rel = "Program Files (x86)/Steam"
        (self.disk / rel / "steamapps").mkdir(parents=True)
        steam = api["selection"](dict(uuid=uuid, relative=rel, kind="steam"))
        old = api["selection"](dict(uuid=uuid, relative=tool["OLD"], kind="folder"))
        self.library = api["TARGETS"] / steam["id"]
        self.catalog = dict(volumes=[dict(uuid=uuid, path=str(self.disk), status="lectura")],
                            folders=[dict(steam, status="activa", path=str(self.library))])
        api["CATALOG"].write_text(json.dumps(self.catalog))
        self.original = json.dumps([steam, old])
        api["CONFIG"].write_text(self.original)
        api["user_config"] = lambda: api["read_json"](api["CONFIG"])
        api["steam_is_running"] = Mock(return_value=False)
        api["register_steam"] = Mock(return_value=True)
        api["atomic_json"] = lambda p, data: p.write_text(json.dumps(data))
        for app, (_, exe) in tool["GAMES"].items():
            apps = self.library / "steamapps"
            binary = apps / "common" / app / exe
            binary.parent.mkdir(parents=True)
            binary.touch()
            (apps / f"appmanifest_{app}.acf").write_text(api["write_vdf"](
                {"AppState": dict(appid=app, installdir=app, StateFlags="4")}))
        for sub in ("config", "steamapps"):
            index = self.base / ".local/share/Steam" / sub / "libraryfolders.vdf"
            index.parent.mkdir(parents=True)
            index.write_text(api["write_vdf"]({"libraryfolders": {"1": {
                "path": str(self.library), "apps": {"570": "1", "230410": "2"}}}}))
        self.index = index

    def check(self, apply=True):
        with patch("os.path.ismount", return_value=True):
            return tool["linux"](self.api, apply)

    def test_backup_and_repeat(self):
        self.assertTrue(self.check())
        saved = next(self.base.glob("prepara-linux-*/*-bibliotecas.json"))
        self.assertEqual(saved.read_text(), self.original)
        self.assertTrue(self.check())
        self.assertEqual([s["kind"] for s in self.api["user_config"]()], ["steam"])

    def test_present(self):
        (self.disk / tool["OLD"]).mkdir()
        self.assertTrue(self.check())
        self.assertEqual(self.api["CONFIG"].read_text(), self.original)

    def test_missing_volume(self):
        self.catalog["volumes"] = []
        self.api["CATALOG"].write_text(json.dumps(self.catalog))
        self.assertTrue(self.check())
        self.assertEqual(self.api["CONFIG"].read_text(), self.original)

    def test_busy(self):
        self.api["steam_is_running"].return_value = True
        self.assertFalse(self.check())
        self.api["register_steam"].assert_not_called()
        self.assertEqual(self.api["CONFIG"].read_text(), self.original)

    def test_read_only_missing_index_entry(self):
        self.index.write_text('"libraryfolders" {}')
        self.assertFalse(self.check(False))
        self.api["register_steam"].assert_not_called()
        self.assertEqual(self.api["CONFIG"].read_text(), self.original)

    def test_missing_binary(self):
        (self.library / "steamapps/common/230410/Warframe.x64.exe").unlink()
        self.assertFalse(self.check(False))


if __name__ == "__main__":
    unittest.main()
