from pathlib import Path
import runpy,types,sys,unittest
sys.modules.setdefault('fcntl',types.ModuleType('fcntl'))
m=runpy.run_path(str(Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-sonido'))
p=m['parse_eq']
class EQ(unittest.TestCase):
 def test_valid(self): self.assertEqual(p(['graves=8','amplitud=45','auriculares=60']),{'graves':8.,'amplitud':45.,'auriculares':60.})
 def test_all_bands(self): self.assertEqual(len(p(['graves=0','cuerpo=1','medios=2','presencia=3','agudos=4','amplitud=5','auriculares=6','intensidad=7'])),8)
 def test_reject(self):
  for args in ([],['unknown=4'],['graves=13'],['intensidad=nan'],['graves=5','graves=7'],['auriculares=101'],['medios']):
   with self.subTest(args=args),self.assertRaises(ValueError): p(args)
 def test_stereo_is_not_hrtf(self):
  state=m['default_state']();state.update(p(['amplitud=50','auriculares=60']))
  values=m['controls'](state)
  self.assertGreater(values['mezcla_l:Gain 3'],0);self.assertLess(values['mezcla_l:Gain 2'],0)
  self.assertNotIn('limite:Input gain (dB)',values)
if __name__=='__main__':unittest.main(verbosity=2)
