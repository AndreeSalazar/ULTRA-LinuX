import runpy,sys,types,unittest
from pathlib import Path
from unittest.mock import patch
sys.modules.setdefault("fcntl",types.ModuleType("fcntl"))
m=runpy.run_path(str(Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-sonido'))
g=m['master'].__globals__
def node(i,n,cl='Audio/Sink',pos='[ FL FR ]'):
 return dict(id=i,type='PipeWire:Interface:Node',info=dict(props={'media.class':cl,'node.name':n,'audio.position':pos}))
fixture=[node(10,'alsa.usb'),node(11,'alsa.hdmi',pos='[ FL FR FC LFE RL RR ]'),node(12,'ultra_sonido'),node(13,'mic','Audio/Source')]
class Audio(unittest.TestCase):
 def test_sinks(self):
  self.assertEqual([s['name'] for s in g['sinks'](fixture)],['alsa.usb','alsa.hdmi'])
  self.assertEqual(len(g['sinks'](fixture)[1]['channels']),6)
 def execute(self,action,volume=.7):
  calls=[]
  def wp(*args):
   calls.append(args)
   if args[0]=='inspect':return 'id 10, type PipeWire:Interface:Node'
   if args[0]=='get-volume':return f'Volume: {volume}'
   return ''
  with patch.dict(g,{'dump':lambda:fixture,'wp':wp,'persist_master':lambda node:calls.append(('persist',node['name']))}):
   g['master'](action)
  return calls
 def test_safe_increase(self):
  self.assertIn(('set-volume','-l','1.0','10','5%+'),self.execute(['subir']))
 def test_no_increase_over_100(self):
  self.assertFalse(any(c[0]=='set-volume' for c in self.execute(['subir'],2)))
 def test_boost_manual(self):
  self.assertIn(('set-volume','-l','5.0','10','5.0000'),self.execute(['valor','500','amplificar']))
 def test_deny_boost_without_permission(self):
  with self.assertRaises(ValueError):self.execute(['valor','500'])
 def test_deny_over_cap(self):
  with self.assertRaises(ValueError):self.execute(['valor','501','amplificar'])
 def test_lower_boost(self):
  self.assertIn(('set-volume','10','5%-'),self.execute(['bajar'],2))
 def test_mute(self):
  self.assertIn(('set-mute','10','toggle'),self.execute(['silencio']))
 def test_sink_confirm(self):
  calls=[]
  def wp(*args):
   calls.append(args)
   return 'id 11, type PipeWire:Interface:Node' if args[0]=='inspect' else ''
  with patch.dict(g,{'dump':lambda:fixture,'wp':wp,'persist_master':lambda node:calls.append(('persist',node['name']))}):
   g['select_sink']('alsa.hdmi')
  self.assertEqual(calls,[('set-default','11'),('inspect','@DEFAULT_AUDIO_SINK@'),('persist','alsa.hdmi')])
 def test_sink_missing(self):
  with patch.dict(g,{'dump':lambda:fixture,'wp':lambda *a:self.fail('called wpctl')}):
   with self.assertRaises(ValueError):g['select_sink']('ultra_sonido')
if __name__=='__main__':unittest.main(verbosity=2)
