import contextlib,io,json,runpy,sys,types,unittest
from pathlib import Path
from unittest.mock import patch
sys.modules.setdefault("fcntl",types.ModuleType("fcntl"))
m=runpy.run_path(str(Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-sonido'))
g=m['master'].__globals__
def node(i,name,kind='Audio/Sink',serial=None):
    return dict(id=i,type='PipeWire:Interface:Node',info=dict(props={
        'media.class':kind,'node.name':name,'object.serial':str(serial if serial is not None else i+100),
        'application.name':name,'audio.position':'[ FL FR ]'}))
def link(i,out,inp,state='active'):
    return dict(id=i,type='PipeWire:Interface:Link',info={'output-node-id':out,'input-node-id':inp,'state':state})
def fixture():
    return [node(10,'alsa.usb'),node(11,'alsa.hdmi'),node(12,'ultra_sonido'),
            node(13,'ultra_sonido.salida','Stream/Output/Audio'),
            node(20,'Brave','Stream/Output/Audio'),node(21,'Capture','Stream/Input/Audio'),
            link(30,13,10)]
class TestAudio053(unittest.TestCase):
    def fake(self,objects=None,default=12):
        if objects is None: objects=fixture()
        calls=[]; levels={10:.7,11:.8,20:.5}; muted=set()
        def wp(*args):
            calls.append(args)
            if args[0]=='inspect':return f'id {default}, type PipeWire:Interface:Node'
            if args[0]=='get-volume':
                i=int(args[1]);return f'Volume: {levels[i]}'+(' [MUTED]' if i in muted else '')
            if args[0]=='set-volume':levels[int(args[-2])]=float(args[-1])
            if args[0]=='set-mute':muted.add(int(args[1]))
            return ''
        return calls,levels,patch.dict(g,{'dump':lambda:objects,'wp':wp,'persist_master':lambda node:None,
            'remembered':lambda:{},'status':lambda **kwargs:{}})
    def test_smart_filter_route(self):
        _,_,p=self.fake()
        with p:self.assertEqual(g['default_sink'](g['sinks'](fixture()),fixture())['id'],10)
    def test_ambiguous_route(self):
        objects=fixture()+[link(31,13,11)]
        _,_,p=self.fake(objects)
        with p,self.assertRaisesRegex(ValueError,'sin salida fisica unica'):g['default_sink'](g['sinks'](objects),objects)
    def test_direct_output(self):
        _,_,p=self.fake(default=11)
        with p:self.assertEqual(g['default_sink'](g['sinks'](fixture()),fixture())['id'],11)
    def test_state_schema(self):
        _,_,p=self.fake()
        with p:
            state=g['master_state']()
            self.assertEqual(state['seleccionado'],'alsa.usb')
            self.assertEqual(state['volumen'],70)
            self.assertEqual([x['id'] for x in state['aplicaciones']],[20])
            self.assertEqual(state['aplicaciones'][0]['serial'],'120')
    def test_master_500(self):
        calls,levels,p=self.fake()
        with p:g['master'](['valor','500','amplificar'])
        self.assertEqual(levels[10],5)
        self.assertIn(('set-volume','-l','5.0','10','5.0000'),calls)
    def test_app_manual_500(self):
        calls,levels,p=self.fake()
        with p:r=g['mixer'](['aplicacion','20','120','valor','500','amplificar'])
        self.assertEqual(r['volumen'],500)
        self.assertEqual(levels[10],.7)
        self.assertIn(('set-volume','-l','5.0','20','5.0000'),calls)
    def test_stale_serial(self):
        calls,_,p=self.fake()
        with p,self.assertRaises(ValueError):g['mixer'](['aplicacion','20','121','valor','50'])
        self.assertEqual(calls,[])
    def test_boost_denied(self):
        calls,_,p=self.fake()
        with p,self.assertRaises(ValueError):g['mixer'](['salida','10','110','valor','500'])
        self.assertEqual(calls,[])
    def test_muted(self):
        _,_,p=self.fake()
        with p:self.assertTrue(g['mixer'](['aplicacion','20','120','silencio'])['silencio'])
    def test_main_entrypoint_json(self):
        _,_,p=self.fake()
        output=io.StringIO()
        with p,patch.object(g['os'],'geteuid',lambda:1000,create=True),patch.object(sys,'argv',['ultra-sonido','audio-nivel','salida','10','110','valor','250','amplificar']),contextlib.redirect_stdout(output):
            g['main']()
        self.assertEqual(json.loads(output.getvalue())['volumen'],250)
if __name__=='__main__':unittest.main(verbosity=2)
