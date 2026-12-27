"""ULTRA: atomically persist a changed regular file; no writes on exact match."""
import os
from pathlib import Path
import stat
import tempfile

def guardar_bytes(path, data, *, mode=0o600, crear_padres=False, prefix='.ultra-cambio-'):
    path=Path(path)
    if not isinstance(data, bytes) or len(data)>16*1024**2:
        raise ValueError('datos de configuracion invalidos o demasiado grandes')
    if type(mode) is not int or mode not in (0o600,0o644):
        raise ValueError('modo de configuracion invalido')
    parent=path.parent
    if crear_padres: parent.mkdir(mode=0o700,parents=True,exist_ok=True)
    if parent.resolve()!=parent.absolute():
        raise ValueError('carpeta de configuracion redirigida')
    # Linux only; all installed consumers execute on ULTRA.
    try: fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK|os.O_CLOEXEC)
    except FileNotFoundError: fd=None
    if fd is not None:
        with os.fdopen(fd,'rb') as f:
            info=os.fstat(f.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.geteuid():
                raise ValueError('archivo de configuracion ajeno o no regular')
            if stat.S_IMODE(info.st_mode)==mode and info.st_size==len(data) and f.read(len(data)+1)==data:
                actual=path.lstat()
                if (actual.st_dev,actual.st_ino,actual.st_mtime_ns,actual.st_size,actual.st_mode)==(
                        info.st_dev,info.st_ino,info.st_mtime_ns,info.st_size,info.st_mode):
                    return False
    fd,tmp=tempfile.mkstemp(prefix=prefix,dir=parent)
    try:
        with os.fdopen(fd,'wb') as f:
            os.fchmod(f.fileno(),mode)
            f.write(data);f.flush();os.fsync(f.fileno())
        os.replace(tmp,path)
        return True
    finally:
        if os.path.exists(tmp):os.unlink(tmp)
