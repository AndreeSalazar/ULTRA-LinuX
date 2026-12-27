#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Ónix sound assets and native selection/admission policy without playing audio."""
import ast
import importlib.util
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock
ROOT=Path(__file__).resolve().parents[1]
def definitions(path,funcs,variables,namespace):
    tree=ast.parse(path.read_text(encoding="utf8"))
    selected=[n for n in tree.body if (isinstance(n,ast.FunctionDef) and n.name in funcs) or
        (isinstance(n,ast.Assign) and any(isinstance(x,ast.Name) and x.id in variables for x in n.targets))]
    exec(compile(ast.Module(body=selected,type_ignores=[]),str(path),"exec"),namespace)
    return namespace
EDITOR=ROOT/"src/compositor-rust/wayland-lab/native-editor.py"
PERSONAL=ROOT/"src/rootfs/bin/ultra-personalizar"
SPEC=importlib.util.spec_from_file_location("onix",ROOT/"scripts/crear_sonidos_onix.py")
REMIX=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(REMIX)
PREVIEW=definitions(EDITOR,{"grafito_preview_command"},{"GRAFITO_SOUND_EVENTS"},{"Path":Path})
class SoundTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
        self.base=Path(self.tmp.name);self.assets=self.base/"etc";self.assets.mkdir()
        for name in ("sonido-aviso.wav","sonido-onix-aviso.wav","sonido-menu.wav","sonido-critico.wav"):
            (self.assets/name).touch()
        self.run=Mock(return_value=None);self.classic=Mock();self.bounded=Mock()
        self.env=definitions(PERSONAL,{"grafito_preferencia","sonar"},{"SONIDOS","BASICOS","EN_JUEGO","VOLUMEN_SONIDO"},
            {"Path":Path,"CONF":self.base/"ultra","ETC":self.assets,"os":SimpleNamespace(environ={"WAYLAND_DISPLAY":"grafito-live"}),
             "leer_estado":lambda:({"sonidos":"basicos"},True),"runtime":lambda:self.base,
             "lanzar":self.classic,"grafito_sonar_bajo_carga":self.bounded})
    def pref(self,key,val):
        (self.base/("grafito-sonidos-"+key)).write_text(val,encoding="utf8")
    def test_all_14_assets_exact_and_bounded(self):
        for name in REMIX.EVENTS:
            old=REMIX.read_pcm(REMIX.DESKTOP/f"sonido-{name}.wav")
            new=REMIX.read_pcm(REMIX.DESKTOP/f"sonido-onix-{name}.wav")
            self.assertEqual(new,REMIX.soften(old,name));self.assertEqual(len(new),len(old))
            self.assertLessEqual(max(map(abs,new)),8200);self.assertEqual(new[0],0);self.assertEqual(new[-1],0)
    def test_grafito_onix_default(self):
        self.env["sonar"]("aviso")
        self.bounded.assert_called_once_with("aviso",self.assets/"sonido-onix-aviso.wav",self.base)
        self.classic.assert_not_called()
    def test_classic_grafito_selection(self):
        self.pref("estilo","clasico");self.env["sonar"]("aviso")
        self.bounded.assert_called_once_with("aviso",self.assets/"sonido-aviso.wav",self.base)
    def test_classic_hyprland_untouched(self):
        self.pref("modo","no");self.env["os"].environ["WAYLAND_DISPLAY"]="wayland-1"
        self.env["sonar"]("aviso")
        self.classic.assert_called_once_with("pw-play","--volume=0.6",str(self.assets/"sonido-aviso.wav"))
        self.bounded.assert_not_called()
    def test_onix_missing_falls_back(self):
        (self.assets/"sonido-onix-aviso.wav").unlink();self.env["sonar"]("aviso")
        self.bounded.assert_called_once_with("aviso",self.assets/"sonido-aviso.wav",self.base)
    def test_mute_and_basic(self):
        self.env["sonar"]("menu");self.pref("modo","no");self.env["sonar"]("aviso")
        self.bounded.assert_not_called();self.classic.assert_not_called()
    def test_all_and_game(self):
        self.pref("modo","si");self.env["sonar"]("menu");self.assertEqual(self.bounded.call_count,1)
        (self.base/"ultra-modo-juego").touch();self.env["sonar"]("aviso")
        self.assertEqual(self.bounded.call_count,1)
        self.env["sonar"]("critico");self.assertEqual(self.bounded.call_count,2)
    def test_bad_preference_rejected(self):
        self.pref("estilo","../other");self.pref("modo","a"*100)
        self.env["sonar"]("aviso")
        self.bounded.assert_called_once_with("aviso",self.assets/"sonido-onix-aviso.wav",self.base)
    def test_unknown_event_rejected(self):
        with self.assertRaises(ValueError):self.env["sonar"]("../x")
    def test_preview_only_fixed_bounded_commands(self):
        f=PREVIEW["grafito_preview_command"]
        args=f("onix","aviso",self.assets)
        self.assertEqual(args,["/usr/bin/timeout","-k","1s","2s","/usr/bin/pw-play","--volume=0.15",str(self.assets/"sonido-onix-aviso.wav")])
        for style,event in (("unknown","aviso"),("onix","../../x"),("onix","inicio")):
            self.assertIsNone(f(style,event,self.assets))
    def lock_context(self,prior=b"0",busy=False):
        fake=SimpleNamespace(O_RDWR=1,O_CREAT=2,O_NOFOLLOW=4,O_CLOEXEC=8,SEEK_SET=0,
          open=Mock(return_value=8),fstat=Mock(return_value=SimpleNamespace(st_mode=stat.S_IFREG,st_uid=1000,st_nlink=1)),
          geteuid=lambda:1000,read=Mock(return_value=prior),lseek=Mock(),ftruncate=Mock(),write=Mock(),close=Mock())
        flock=SimpleNamespace(LOCK_EX=1,LOCK_NB=2,flock=Mock(side_effect=BlockingIOError() if busy else None))
        env=definitions(PERSONAL,{"grafito_sonar_bajo_carga"},{"VOLUMEN_SONIDO"},{"os":fake,"stat":stat,"fcntl":flock,
            "time":SimpleNamespace(monotonic=lambda:11.),"subprocess":SimpleNamespace(run=self.run,DEVNULL=-1,TimeoutExpired=subprocess.TimeoutExpired)})
        return env["grafito_sonar_bajo_carga"],fake
    def test_bounded_player_and_close(self):
        f,osmock=self.lock_context();f("aviso",self.assets/"sonido-aviso.wav",self.base)
        self.run.assert_called_once();self.assertEqual(self.run.call_args.kwargs["timeout"],2)
        osmock.close.assert_called_once_with(8)
    def test_busy_and_recent_drop(self):
        for kwargs in ({"busy":True},{"prior":b"10.9"}):
            f,osmock=self.lock_context(**kwargs);f("aviso",self.assets/"sonido-aviso.wav",self.base)
            osmock.close.assert_called_once_with(8)
        self.run.assert_not_called()
    def test_timeout_releases_lock(self):
        f,osmock=self.lock_context();self.run.side_effect=subprocess.TimeoutExpired("pw-play",2)
        f("aviso",self.assets/"sonido-aviso.wav",self.base);osmock.close.assert_called_once_with(8)
if __name__=="__main__":unittest.main(verbosity=2)
