#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Validate Grafito audit checklist structure; does not certify implementation."""
from pathlib import Path
import json,re,unittest
ROOT=Path(__file__).resolve().parents[1]
RULES=ROOT/'docs/GRAFITO-054-REGLAS-VULKAN-KMS.json'
DOC=ROOT/'docs/GRAFITO-054-REGLAS-VULKAN-KMS.md'
class Contracts(unittest.TestCase):
    def setUp(self):self.data=json.loads(RULES.read_text(encoding='utf8'));self.rules=self.data['rules'];self.groups=self.data['groups']
    def test_ids_unique_and_complete(self):
        ids=[r['id'] for r in self.rules];self.assertEqual(len(ids),len(set(ids)));self.assertGreaterEqual(len(ids),100)
        for r in self.rules:
            self.assertIn(r['group'],self.groups);self.assertRegex(r['id'],r'^'+re.escape(r['group'])+r'-\d\d$');self.assertIn(r['priority'],('P0','P1','P2','P3'));self.assertTrue(r['rule'].strip() and r['gate'].strip())
    def test_scope_exists(self):
        base=(ROOT/'src/compositor-rust').resolve()
        for g in self.groups.values():
            for path in g['scope']:
                p=(base/path).resolve();self.assertTrue(p.is_relative_to(base) and p.is_file(),str(p))
    def test_mark_verified_requires_evidence(self):
        for r in self.rules:
            self.assertIn(r['status'],('pendiente','aplicado','verificado','desactualizado'))
            if r['status'] in ('aplicado','verificado'):self.assertTrue(r.get('evidence'),'No declarative approval without source')
    def test_markdown_registry_consistent(self):
        text=DOC.read_text(encoding='utf8');documented=re.findall(r'^\| ([A-Z]+-\d\d) \| P[0-3] \|',text,re.M);self.assertEqual(documented,[r['id'] for r in self.rules]);self.assertIn('P0',text)
if __name__=='__main__':unittest.main(verbosity=2)
