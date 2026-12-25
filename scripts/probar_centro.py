#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
import runpy
import unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
M=runpy.run_path(str(ROOT/'src/rootfs/bin/ultra-centro'))
class Center(unittest.TestCase):
    def test_search(self):
        self.assertTrue(M['matches']('configuracion pantalla',('Configuración de la pantalla',)))
        self.assertFalse(M['matches']('pantalla ; rm',('Pantalla',)))
    def test_workspaces(self):
        data=M['workspace_data']([{'workspace':{'id':1},'title':'Editor'},{'workspace':{'id':7},'title':'x\nabc'},{'workspace':{'id':22},'title':'otro'},{'workspace':{'id':1},'title':'ULTRA Desktop'},{'workspace':{'id':True},'title':'wrong'}],{'id':7})
        self.assertEqual(len(data),9)
        self.assertEqual(data[0][3],['Editor'])
        self.assertEqual(data[6][2:],(True,['x abc']))
        self.assertEqual(sum(len(x[3]) for x in data),2)
    def test_fixed_argv(self):
        for icon,name,detail,key,argv in M['APPS']+M['SETTINGS']:
            self.assertIsInstance(argv,tuple)
            self.assertNotIn(argv[0],('bash','sh','eval','sudo'))
            self.assertTrue(name and detail)
if __name__=='__main__': unittest.main(verbosity=2)
