#!/usr/bin/env python3
import json
import runpy
import unittest
from pathlib import Path

m=runpy.run_path(str(Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-diagnostico-gta'))

class Gta(unittest.TestCase):
    def test_categories_not_raw_log(self):
        r=m['classify']('token=secreto user@example.invalid VK_ERROR_DEVICE_LOST\nBattleye\nwine: unimplemented function\nEpicGamesLauncher.exe c0000135\ninvalid request')
        self.assertEqual(r['vulkan_d3d_error'],1)
        self.assertEqual(r['dll_ausente'],1)
        self.assertEqual(r['epic_launcher_error'],1)
        self.assertEqual(r['autenticacion_error'],1)
        self.assertEqual(r['wine_incompatible'],1)
        self.assertEqual(r['battleye_mencion'],1)
        self.assertNotIn('secreto',json.dumps(r))
    def test_missing_is_not_clear(self):
        self.assertEqual(m['inspect'](Path('not-a-real-home'))['status'],'no_log')
if __name__=='__main__':unittest.main()
