#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
import runpy
import unittest
from pathlib import Path

gate=runpy.run_path(str(Path(__file__).with_name('validar_ssd_kconfig.py')))
fragment=gate['FRAGMENT'].read_text()
def fixture():
    return fragment+'\n'+'\n'.join('CONFIG_'+k+'='+v for k,v in gate['DEPENDENCIES'].items())

class TestKernelConfig(unittest.TestCase):
    def test_exact(self):
        self.assertTrue(gate['audit'](fragment,fixture())['pass_gate'])
    def test_auto_disabled_gate(self):
        for k in ('BLK_WBT_MQ','LRU_GEN_ENABLED','ZRAM_WRITEBACK'):
            config=fixture().replace('# CONFIG_'+k+' is not set','CONFIG_'+k+'=y')
            self.assertIn(k,gate['audit'](fragment,config)['failures'])
    def test_missing_not_disabled(self):
        self.assertIn('LRU_GEN',gate['audit'](fragment,fixture().replace('CONFIG_LRU_GEN=y',''))['failures'])
    def test_missing_dependency(self):
        self.assertIn('CGROUP_WRITEBACK',gate['audit'](fragment,fixture().replace('CONFIG_CGROUP_WRITEBACK=y',''))['failures'])
    def test_module_vs_builtin(self):
        self.assertIn('IOSCHED_BFQ',gate['audit'](fragment,fixture().replace('CONFIG_IOSCHED_BFQ=m','CONFIG_IOSCHED_BFQ=y'))['failures'])
    def test_duplicate(self):
        with self.assertRaises(ValueError):gate['symbols']('CONFIG_SWAP=y\nCONFIG_SWAP=n')
if __name__=='__main__':unittest.main()
