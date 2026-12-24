#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
import runpy
import unittest
from pathlib import Path

ab=runpy.run_path(str(Path(__file__).with_name('ultra-ab-plan.py')))
old=dict(profile='pc',kernel_release='7.3.0-rc7-pc-A',kernel_sha256='a'*64,
         system_sha256='b'*64,kernel_bytes=20_000_000,system_bytes=2_900_000_000)
new=dict(old,kernel_release='7.3.0-rc7-pc-B',system_sha256='c'*64)
checks={k:True for k in ab['CHECKS']}

def plan(**change):
    opts=dict(active=old,candidate=new,boot_order=[99,7,11],current_entry=7,candidate_entry=21,
              verified=True,healthy=True,free_bytes=4_000_000_000)
    opts.update(change)
    return ab['begin'](**opts)

class Ab(unittest.TestCase):
    def test_trial_keeps_previous_and_order(self):
        s=plan()
        self.assertEqual(s['trial_order'],[7,99,11])
        self.assertEqual(s['requested_boot_next'],21)
        self.assertFalse(s['writes_performed'])
        self.assertNotEqual(s['candidate_system'],'ULTRA/sistema-'+old['kernel_release']+'.erofs')
    def test_same_uname_cannot_coexist(self):
        with self.assertRaisesRegex(ValueError,'unico'):plan(candidate=dict(new,kernel_release=old['kernel_release']))
    def test_invalid_inputs(self):
        for opts in ({'verified':False},{'healthy':False},{'free_bytes':1},{'boot_next':99},
                     {'candidate_entry':99},{'boot_order':[7,7]},{'candidate':dict(new,profile='generico')},
                     {'candidate':dict(new,kernel_release='../unsafe')},{'candidate':dict(new,system_bytes=2**32)}):
            with self.subTest(opts=opts),self.assertRaises(ValueError):plan(**opts)
    def test_promote_only_after_all_checks(self):
        state=plan()
        r=ab['evaluate'](state,21,new['kernel_release'],None,checks)
        self.assertEqual(r['action'],'promote')
        self.assertEqual(r['boot_order'],[21,7,99,11])
        for key in checks:
            self.assertEqual(ab['evaluate'](state,21,new['kernel_release'],None,dict(checks,**{key:False}))['action'],'hold')
    def test_rollback_and_pending(self):
        state=plan()
        self.assertEqual(ab['evaluate'](state,7,old['kernel_release'],21,{})['action'],'hold')
        r=ab['evaluate'](state,7,old['kernel_release'],None,{})
        self.assertEqual(r['action'],'rollback')
        self.assertEqual(r['boot_order'],[99,7,11])
        self.assertTrue(r['keep_candidate'])
        self.assertEqual(ab['evaluate'](state,99,'other',None,{})['action'],'hold')

if __name__=='__main__':unittest.main()
