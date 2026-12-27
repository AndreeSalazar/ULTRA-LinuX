#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Unit-test actual settings callbacks without a physical sound device or GTK session."""
import ast
from pathlib import Path
import unittest
from types import SimpleNamespace
ROOT=Path(__file__).resolve().parents[1]
TREE=ast.parse((ROOT/'src/compositor-rust/wayland-lab/native-editor.py').read_text(encoding='utf8'))
SETTINGS=next(n for n in TREE.body if isinstance(n,ast.FunctionDef) and n.name=='settings')
class Slider:
    def __init__(self,v=0):self.value=v;self.cap=100
    def set_range(self,lo,hi):self.cap=hi
    def set_value(self,v):self.value=v
    def get_value(self):return self.value
class Switch:
    def __init__(self,active):self.active=active
    def get_active(self):return self.active
    def set_active(self,value):self.active=value
class Dialog:
    def __init__(self,response):self.response=response
    def format_secondary_text(self,*a):pass
    def add_buttons(self,*a):pass
    def set_default_response(self,*a):pass
    def run(self):return self.response
    def destroy(self):pass
class TestSettings(unittest.TestCase):
    def env(self,boost=False,response=0):
        calls=[];removed=[];status=[]
        e=dict(state=dict(busy=False,timer=6,mix_timer=7,actual=68.,mix_actual=26.,updating=False,mix_available=True,mix_target=('aplicacion','22','122')),boost=Switch(boost),scale=Slider(68),mix_scale=Slider(26),win=None,info=SimpleNamespace(set_text=status.append),request=lambda args:calls.append(args),GLib=SimpleNamespace(source_remove=removed.append),Gtk=SimpleNamespace(MessageDialog=lambda **_:Dialog(response),MessageType=SimpleNamespace(WARNING=1),ButtonsType=SimpleNamespace(NONE=0),ResponseType=SimpleNamespace(CANCEL=0,OK=1)))
        for name in ['boost_changed','set_volume','set_mix_volume','rate_selected','apply_style','game_tool']:
            f=next(n for n in SETTINGS.body if isinstance(n,ast.FunctionDef) and n.name==name)
            exec(compile(ast.Module(body=[f],type_ignores=[]),'<settings callback>','exec'),e)
        return e,calls,removed,status
    def test_boost_cancel_no_change(self):
        e,c,r,_=self.env(True,0);e['boost_changed'](None)
        self.assertFalse(e['boost'].active);self.assertEqual(e['scale'].cap,100);self.assertEqual(e['scale'].value,68);self.assertEqual(e['mix_scale'].cap,100);self.assertEqual(c,[]);self.assertEqual(r,[6,7])
    def test_boost_approval_only_unlocks(self):
        e,c,r,_=self.env(True,1);e['boost_changed'](None)
        self.assertEqual(e['scale'].cap,500);self.assertEqual(e['scale'].value,68);self.assertEqual(e['mix_scale'].value,26);self.assertEqual(c,[]);self.assertEqual(r,[6,7]);self.assertFalse(e['state']['updating'])
    def test_master_normal_cap(self):
        e,c,*_=self.env(False);e['scale'].value=500;e['set_volume']();self.assertEqual(c,[['maestro','valor','100']])
    def test_master_explicit_500(self):
        e,c,*_=self.env(True,1);e['boost_changed'](None);e['scale'].value=500;e['set_volume']();self.assertEqual(c,[['maestro','valor','500','amplificar']])
    def test_stream_specific_identity(self):
        e,c,*_=self.env(True,1);e['boost_changed'](None);e['mix_scale'].value=250;e['set_mix_volume']();self.assertEqual(c,[['audio-nivel','aplicacion','22','122','valor','250','amplificar']])
    def test_stream_unavailable(self):
        e,c,*_=self.env(False);e['state']['mix_available']=False;e['set_mix_volume']();self.assertEqual(c,[])
    def test_initial_mode_does_not_write_and_user_mode_autosaves(self):
        e,c,*_=self.env();e.update(selected=['1920x1080@75'],rate_buttons={},mode_ready=[False],save_mode=lambda _:c.append(e['selected'][0]));e['rate_selected']('1920x1080@75');self.assertFalse(c);e['mode_ready'][0]=True;e['rate_selected']('1920x1080@60');self.assertEqual(c,['1920x1080@60'])
    def test_style_persists_and_invalid_is_ignored(self):
        e,c,*_=self.env();classes=set();labels=[];writes=[];status=[];refresh=[]
        context=SimpleNamespace(remove_class=lambda k:classes.discard(k),add_class=classes.add)
        label=SimpleNamespace(set_text=labels.append);outer=SimpleNamespace(get_children=lambda:[SimpleNamespace(get_children=lambda:[label])])
        e.update(win=SimpleNamespace(get_style_context=lambda:context),outer=outer,brand_style=label,style_buttons={},style_result=[SimpleNamespace(set_text=status.append)],style_refreshers=[refresh.append],style_state=['onix'],style_path='fixture-style',atomic=lambda *args:writes.append(args),mark=lambda *args:None)
        e['apply_style']('eclipse');self.assertEqual(e['style_state'],['eclipse']);self.assertEqual(classes,{'grafito-eclipse'});self.assertEqual(writes,[('fixture-style','eclipse\n','.grafito-style-')]);self.assertEqual(refresh,['eclipse'])
        e['apply_style']('bad');self.assertEqual(len(writes),1);e['apply_style']('onix',False);self.assertFalse(classes);self.assertEqual(len(writes),1)
    def test_game_tools_only_send_allowed_codes_and_handle_missing_session(self):
        from contextlib import nullcontext
        e,*_=self.env()
        events=[];messages=[];timeouts=[]
        sock=SimpleNamespace(sendto=lambda data,path:events.append((data,path)),settimeout=timeouts.append)
        runtime={"XDG_RUNTIME_DIR":"test-runtime"}
        e.update(Path=Path,os=SimpleNamespace(environ=runtime),play_status=SimpleNamespace(set_text=messages.append),
                 socket=SimpleNamespace(AF_UNIX=1,SOCK_DGRAM=2,socket=lambda *_:nullcontext(sock)))
        codes=(0x65,0x5b,0x62,0x63)
        for code in (*codes,0x41,0xff):e["game_tool"](None,code)
        self.assertEqual(events,[(bytes([code]),str(Path("test-runtime")/"grafito-actions")) for code in codes])
        self.assertEqual(timeouts,[.15]*4)
        runtime.clear()
        e["game_tool"](None,0x62)
        self.assertIn("no está disponible",messages[-1])
        self.assertEqual(len(events),4)
    def test_no_audio_write_while_busy(self):
        e,c,*_=self.env(True,1);e['state']['busy']=True;self.assertTrue(e['set_volume']());self.assertTrue(e['set_mix_volume']());self.assertFalse(c)
if __name__=='__main__':unittest.main(verbosity=2)
