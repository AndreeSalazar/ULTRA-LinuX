"""Headless regressions for ULTRA Archivos GTK-independent clipboard behavior."""
from pathlib import Path
from runpy import run_path
import unittest
from unittest.mock import patch
from types import SimpleNamespace

ROOT=Path(__file__).resolve().parents[1]
F=run_path(str(ROOT/'src/rootfs/bin/ultra-archivos'))
encode=F['encode_clipboard'];decode=F['decode_clipboard']
scope=F['perform_transfers'].__globals__

class Clipboard(unittest.TestCase):
    def test_cut_round_trip_preserves_bytes(self):
        data=[b'/home/ultra/mi carpeta',b'/home/ultra/invalid-\xff',b'/home/ultra/tab\tnewline\n']
        self.assertEqual(decode(F['GNOME_FILES'],encode('cut',data)),('cut',data))
    def test_external_uri_list_is_copy(self):
        self.assertEqual(decode(F['URI_LIST'],b'#comment\r\nfile:///tmp/a\r\nfile:///tmp/a\r\nfile:///tmp/b%20c\r\n'),('copy',[b'/tmp/a',b'/tmp/b c']))
    def test_rejects_external_or_nonabsolute(self):
        for bad in [b'cut\nfile://remote/a\n',b'copy\nfile:relative\n',b'copy\nfile:///a%00x\n',b'move\nfile:///a\n',b'cut\nhttps://example.invalid/a\n']:
            with self.subTest(bad=bad),self.assertRaises(ValueError):decode(F['GNOME_FILES'],bad)
    def test_partial_cut_remaining_and_exact_arguments(self):
        results=[]
        def fake_engine(a):
            results.append(a)
            if a[1]==b'/tmp/b':raise RuntimeError('destino existe; no se sobrescribe')
        with patch.dict(scope,{'engine':fake_engine}):
            errors,left=F['perform_transfers']('cut',[b'/tmp/a',b'/tmp/b',b'/tmp/c'],b'/tmp/dest')
        self.assertEqual(results,[['mover',x,b'/tmp/dest'] for x in (b'/tmp/a',b'/tmp/b',b'/tmp/c')])
        self.assertEqual(left,[b'/tmp/b'])
        self.assertEqual(len(errors),1)
        self.assertIn('no se sobrescribe',errors[0])
    def test_gnome_preferred_when_both_advertised(self):
        payload=encode('cut',[b'/tmp/f'])
        calls=[]
        def fake_run(args,**kw):
            calls.append(args)
            return SimpleNamespace(returncode=0,stdout=(b'text/uri-list\nx-special/gnome-copied-files\n' if '--list-types' in args else payload))
        with patch.object(F['subprocess'],'run',fake_run):v=F['read_clipboard']()
        self.assertEqual(v,(F['GNOME_FILES'],payload,('cut',[b'/tmp/f'])))
        self.assertIn(F['GNOME_FILES'],calls[-1])
    def test_local_fallback_does_not_paste_unchanged_global_selection(self):
        old=(F['URI_LIST'],b'file:///tmp/old',('copy',[b'/tmp/old']))
        local=('cut',[b'/tmp/new'],old[:2])
        choose=F['choose_file_clipboard']
        self.assertEqual(choose(old,local),('cut',[b'/tmp/new'],True))
        changed=(F['URI_LIST'],b'file:///tmp/changed',('copy',[b'/tmp/changed']))
        self.assertEqual(choose(changed,local),('copy',[b'/tmp/changed'],False))
        self.assertEqual(choose(None,local),('cut',[b'/tmp/new'],True))
    def test_write_uses_cut_mime_not_text(self):
        calls=[]
        def fake_run(args,**kw):calls.append((args,kw));return SimpleNamespace(returncode=0)
        with patch.object(F['subprocess'],'run',fake_run):result=F['write_clipboard']('cut',[b'/tmp/f'])
        self.assertEqual(result,b'cut\nfile:///tmp/f\n')
        self.assertEqual(calls[0][0],['/usr/bin/wl-copy','--type',F['GNOME_FILES']])
        self.assertEqual(calls[0][1]['input'],result)
if __name__=='__main__':unittest.main()
