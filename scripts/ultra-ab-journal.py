#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""A/B transaction journal and observation-only reconciliation.

No EFI writes, no partition writes, no signature verification. The journal
adapter writes only its fixed state file inside a supplied state directory.
The future privileged installer must obtain verified firmware observations.
"""
import json
import os
from pathlib import Path
import runpy
import stat
import tempfile

AB=runpy.run_path(str(Path(__file__).with_name('ultra-ab-plan.py')))
LIMIT=32768
PHASES={'staged','armed','promote_requested','rollback_requested','promoted','rolled_back'}


def valid_plan(plan):
    if not isinstance(plan,dict) or plan.get('schema')!=1 or plan.get('phase')!='staged':
        raise ValueError('plan invalido')
    expected=AB['begin'](plan['old'],plan['new'],plan['original_order'],plan['current'],plan['target'],
                         verified=True,healthy=True,free_bytes=plan['required_bytes'])
    if expected!=plan:raise ValueError('plan alterado')
    return plan


def start(plan):
    return dict(schema=1,generation=0,phase='staged',plan=valid_plan(plan),expected_order=None)


def validate(record):
    if not isinstance(record,dict) or record.get('schema')!=1 or type(record.get('generation')) is not int or record['generation']<0 or record.get('phase') not in PHASES:
        raise ValueError('registro invalido')
    plan=valid_plan(record['plan'])
    phase=record['phase']
    wanted=None
    if phase in ('promote_requested','promoted'):
        wanted=[plan['target'],plan['current'],*[x for x in plan['original_order'] if x!=plan['current']]]
    elif phase in ('rollback_requested','rolled_back'):wanted=plan['original_order']
    if record.get('expected_order')!=wanted:raise ValueError('orden de reconciliacion alterado')
    return record


def step(record,event,observation):
    """State advances only after a verified readback, not after requesting writes."""
    validate(record)
    if not isinstance(observation,dict):raise ValueError('observacion invalida')
    phase=record['phase'];plan=record['plan']
    updated=dict(record)
    if event=='armed' and phase=='staged':
        if observation.get('boot_order')!=plan['trial_order'] or observation.get('boot_next')!=plan['target']:
            raise ValueError('EFI no confirma orden de prueba y BootNext')
        updated['phase']='armed'
    elif event=='boot' and phase in ('staged','armed'):
        # A crash after writing EFI but before "armed" is recoverable: only
        # decide from the observed BootCurrent/release and consumed BootNext.
        decision=AB['evaluate'](plan,observation.get('boot_current'),observation.get('kernel_release'),
                                 observation.get('boot_next'),observation.get('checks'))
        if decision['action']=='hold':return updated,decision
        updated['phase']=decision['action']+'_requested'
        updated['expected_order']=decision['boot_order']
    elif event=='readback' and phase in ('promote_requested','rollback_requested'):
        promoted=phase=='promote_requested'
        expected_entry=plan['target'] if promoted else plan['current']
        expected_release=plan['new' if promoted else 'old']['kernel_release']
        if observation.get('boot_order')!=record['expected_order'] or observation.get('boot_next') is not None or observation.get('boot_current')!=expected_entry or observation.get('kernel_release')!=expected_release:
            raise ValueError('lectura EFI/arranque no coincide; transaccion sigue pendiente')
        updated['phase']='promoted' if promoted else 'rolled_back'
    else:raise ValueError('transicion no permitida')
    updated['generation']+=1
    validate(updated)
    return updated,dict(action='persist',phase=updated['phase'],writes_performed=False)


def _check_dir(directory):
    info=directory.lstat()
    if not stat.S_ISDIR(info.st_mode) or directory.is_symlink():raise ValueError('directorio de estado invalido')
    if os.name=='posix' and (info.st_uid!=os.geteuid() or info.st_mode&0o022):
        raise ValueError('directorio de estado no privado')


def load(directory):
    _check_dir(directory)
    path=directory/'ab-journal.json'
    if path.is_symlink():raise ValueError('registro no regular')
    try:fd=os.open(path,os.O_RDONLY|getattr(os,'O_NOFOLLOW',0)|getattr(os,'O_NONBLOCK',0))
    except FileNotFoundError:return None
    with os.fdopen(fd,'rb') as stream:
        info=os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size>LIMIT:
            raise ValueError('registro no regular o demasiado grande')
        if os.name=='posix' and (info.st_uid!=os.geteuid() or info.st_mode&0o022):
            raise ValueError('registro no privado')
        data=stream.read(LIMIT+1)
    if len(data)>LIMIT:raise ValueError('registro demasiado grande')
    return validate(json.loads(data))


def persist(directory,record,expected_generation):
    """Atomic compare-and-swap under an advisory lock; fsync file then directory on Linux."""
    validate(record);_check_dir(directory)
    path=directory/'ab-journal.lock'
    if path.is_symlink():raise ValueError('lock inseguro')
    fd=os.open(path,os.O_RDWR|os.O_CREAT|getattr(os,'O_NOFOLLOW',0),0o600)
    with os.fdopen(fd,'r+b') as lock:
        info=os.fstat(lock.fileno())
        if not stat.S_ISREG(info.st_mode) or (os.name=='posix' and (info.st_uid!=os.geteuid() or info.st_mode&0o022)):
            raise ValueError('lock inseguro')
        if os.name=='posix':
            import fcntl
            fcntl.flock(lock.fileno(),fcntl.LOCK_EX)
        else:
            import msvcrt
            lock.seek(0)
            msvcrt.locking(lock.fileno(),msvcrt.LK_LOCK,1)
        previous=load(directory)
        actual=None if previous is None else previous['generation']
        if actual!=expected_generation or record['generation']!=(0 if actual is None else actual+1):
            raise ValueError('generacion obsoleta')
        raw=(json.dumps(record,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n').encode()
        if len(raw)>LIMIT:raise ValueError('registro demasiado grande')
        fd,temp=tempfile.mkstemp(prefix='.ab-journal-',dir=directory)
        try:
            with os.fdopen(fd,'wb') as stream:
                stream.write(raw)
                stream.flush()
                os.fsync(stream.fileno())
            os.replace(temp,directory/'ab-journal.json')
            if os.name=='posix':
                directory_fd=os.open(directory,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
                try:os.fsync(directory_fd)
                finally:os.close(directory_fd)
        finally:
            if os.path.exists(temp):os.unlink(temp)
        # Closing the file releases its OS lock, including after process failure.
