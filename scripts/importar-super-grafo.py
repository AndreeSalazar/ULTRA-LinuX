
from pathlib import Path
import subprocess, tarfile, io, json, hashlib, tempfile, time, argparse

ROOT=Path(__file__).resolve().parents[1]
APPS=ROOT/'src/apps'
MANIFEST='.super-grafo-import.json'
ALLOW=('ultra-carpetas','carpetas-nucleo','python/super_neuronal','Museo','docs/museo-ub.json','COPYING')
def sha(path):
    with path.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()
def verify(root=None):
    root=APPS if root is None else root
    manifest=json.loads((root/MANIFEST).read_text(encoding='utf-8'))
    if manifest.get('schema')!=1 or not manifest.get('local_only') or not manifest.get('files'):
        raise ValueError('Manifiesto privado invalido')
    for f in manifest['files']:
        p=(root/f['path']).resolve()
        if not p.is_relative_to(root.resolve()) or not p.is_file() or p.stat().st_size!=f['bytes'] or sha(p)!=f['sha256']:
            raise ValueError('Fuente importada cambiada o ausente: '+f['path'])
    return manifest
def imported(source):
    source=source.resolve(strict=True)
    if not source.is_dir() or source==ROOT or ROOT.is_relative_to(source): raise ValueError('Origen invalido')
    commit=subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()
    status=subprocess.check_output(['git','-C',str(source),'status','--porcelain'],text=True)
    if status.strip(): raise ValueError('SUPER GRAFO tiene cambios sin commit: no se exporta una revision ambigua')
    out=ROOT/'build';out.mkdir(exist_ok=True)
    stage=Path(tempfile.mkdtemp(prefix='sg-import-',dir=out))
    data=subprocess.check_output(['git','-C',str(source),'archive','--format=tar',commit,'--',*ALLOW])
    files=[]
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for item in tar.getmembers():
            if item.isdir():continue
            p=(stage/item.name).resolve()
            if not item.isfile() or not p.is_relative_to(stage.resolve()) or item.size>32*1024**2:
                raise ValueError('Entrada inesperada: '+item.name)
            if any(x in ('target','.git','.venv','__pycache__') for x in Path(item.name).parts):
                raise ValueError('No se importan caches ni datos locales')
            p.parent.mkdir(parents=True,exist_ok=True)
            raw=tar.extractfile(item).read()
            if len(raw)!=item.size:raise ValueError('Archivo truncado')
            p.write_bytes(raw)
            files.append(dict(path=item.name,bytes=item.size,sha256=hashlib.sha256(raw).hexdigest()))
    record=dict(schema=1,commit=commit,local_only=True,files=sorted(files,key=lambda f:f['path']))
    (stage/MANIFEST).write_text(json.dumps(record,indent=2,ensure_ascii=False)+'\n',encoding='utf-8',newline='\n')
    verify(stage)
    backup=out/('sg-anterior-'+time.strftime('%Y%m%d-%H%M%S'))
    if backup.exists():raise ValueError('Respaldo ya existe')
    if APPS.exists():
        if APPS.resolve()!=ROOT/'src/apps':raise ValueError('Destino no esperado')
        APPS.rename(backup)
    try: stage.rename(APPS)
    except BaseException:
        if backup.exists() and not APPS.exists(): backup.rename(APPS)
        raise
    verify()
    print(f'IMPORTADO {commit} {len(files)} archivos {sum(f["bytes"] for f in files)} bytes')
    if backup.exists():print('Conservado anterior:',backup)
def main():
    p=argparse.ArgumentParser()
    g=p.add_mutually_exclusive_group(required=True)
    g.add_argument('--origen',type=Path)
    g.add_argument('--verificar',action='store_true')
    g.add_argument('--lista',action='store_true',help='Lista exacta de archivos privados verificados para construir localmente')
    a=p.parse_args()
    if a.origen: imported(a.origen)
    else:
        m=verify()
        if a.lista:
            for f in m['files']:print('src/apps/'+f['path'])
            print('src/apps/'+MANIFEST)
        else:print(f'SUPER GRAFO {m["commit"]} {len(m["files"])} archivos OK, local_only')
if __name__=='__main__':main()
