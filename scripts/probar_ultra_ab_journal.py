#!/usr/bin/env python3
import pathlib
import runpy
import tempfile
import unittest
from unittest.mock import patch
m=runpy.run_path(str(pathlib.Path(__file__).with_name('ultra-ab-journal.py')))
ab=m['AB']
old=dict(profile='pc',kernel_release='7.3-pc-A',kernel_sha256='a'*64,
         system_sha256='b'*64,kernel_bytes=20_000_000,system_bytes=2_900_000_000)
new=dict(old,kernel_release='7.3-pc-B',system_sha256='c'*64)
plan=ab['begin'](old,new,[99,7],7,21,verified=True,healthy=True,free_bytes=4_000_000_000)
checks={k:True for k in ab['CHECKS']}
armed_obs=dict(boot_order=[7,99],boot_next=21)
candidate_obs=dict(boot_current=21,kernel_release=new['kernel_release'],boot_next=None,checks=checks)

class Journal(unittest.TestCase):
    def test_readback_not_request_promotes(self):
        state=m['start'](plan)
        state,_=m['step'](state,'armed',armed_obs)
        state,_=m['step'](state,'boot',candidate_obs)
        self.assertEqual(state['phase'],'promote_requested')
        with self.assertRaises(ValueError):m['step'](state,'readback',dict(candidate_obs,boot_order=[7,99]))
        state,_=m['step'](state,'readback',dict(candidate_obs,boot_order=[21,7,99]))
        self.assertEqual(state['phase'],'promoted')
        self.assertEqual(state['generation'],3)
    def test_crash_between_efi_and_persist(self):
        record=m['start'](plan)
        new_record,_=m['step'](record,'boot',candidate_obs)
        self.assertEqual(record['phase'],'staged')
        self.assertEqual(new_record['phase'],'promote_requested')
    def test_boot_next_unconsumed_or_checks_missing_holds(self):
        record=m['start'](plan)
        for obs in (dict(candidate_obs,boot_next=21),dict(candidate_obs,checks={})):
            updated,result=m['step'](record,'boot',obs)
            self.assertEqual(updated,record)
            self.assertEqual(result['action'],'hold')
    def test_rollback_requires_readback(self):
        rec=m['start'](plan)
        obs=dict(boot_current=7,kernel_release=old['kernel_release'],boot_next=None,checks={})
        rec,_=m['step'](rec,'boot',obs)
        self.assertEqual(rec['phase'],'rollback_requested')
        rec,_=m['step'](rec,'readback',dict(obs,boot_order=[99,7]))
        self.assertEqual(rec['phase'],'rolled_back')
    def test_atomic_failure_preserves_previous(self):
        with tempfile.TemporaryDirectory() as d:
            path=pathlib.Path(d)
            r0=m['start'](plan);m['persist'](path,r0,None)
            r1,_=m['step'](r0,'armed',armed_obs)
            with patch.object(m['os'],'replace',side_effect=OSError('simulated failure')):
                with self.assertRaises(OSError):m['persist'](path,r1,0)
            self.assertEqual(m['load'](path),r0)
            m['persist'](path,r1,0)
            self.assertEqual(m['load'](path),r1)
            with self.assertRaises(ValueError):m['persist'](path,r1,0)
    def test_corrupt_state_refused(self):
        r=m['start'](plan)
        with self.assertRaises(ValueError):m['validate'](dict(r,plan=dict(plan,trial_order=[21,7,99])))
if __name__=='__main__':unittest.main()
