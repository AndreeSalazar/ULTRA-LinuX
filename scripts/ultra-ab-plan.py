#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Pure A/B boot transaction planner. No file writes, EFI access or signature verification.

The future privileged installer must supply verified manifest/firmware state
and carry out the plan durably. This module is not an installer.
"""
import re

NAME=re.compile(r'[0-9A-Za-z][0-9A-Za-z._+-]{0,95}')
SHA=re.compile(r'[0-9a-f]{64}')
FAT_MAX=4294967295
HEADROOM=64*1024**2
CHECKS=frozenset(('image_hash','profile','storage','graphics','desktop','network'))


def bootnum(n):
    if type(n) is not int or not 0<=n<=0xffff: raise ValueError('entrada EFI invalida')
    return n


def order(values):
    if not isinstance(values,(tuple,list)) or not 1<=len(values)<=256:raise ValueError('BootOrder invalido')
    result=tuple(bootnum(n) for n in values)
    if len(set(result))!=len(result):raise ValueError('BootOrder duplicado')
    return result


def release(v):
    if not isinstance(v,dict) or v.get('profile') not in ('pc','generico'):
        raise ValueError('perfil no admitido')
    name=v.get('kernel_release')
    if not isinstance(name,str) or not NAME.fullmatch(name) or name in ('.','..'):
        raise ValueError('kernel_release invalido')
    for key in ('kernel_sha256','system_sha256'):
        if not isinstance(v.get(key),str) or not SHA.fullmatch(v[key]):
            raise ValueError('huella invalida')
    for key in ('kernel_bytes','system_bytes'):
        if type(v.get(key)) is not int or not 0<v[key]<=FAT_MAX:raise ValueError('archivo fuera de rango FAT32')
    return dict(profile=v['profile'],kernel_release=name,kernel_sha256=v['kernel_sha256'],
                system_sha256=v['system_sha256'],kernel_bytes=v['kernel_bytes'],system_bytes=v['system_bytes'])


def begin(active,candidate,boot_order,current_entry,candidate_entry,*,verified,healthy,free_bytes,
          boot_next=None,pending=False):
    """Prepare a simulated trial without replacing a running image."""
    old,new=release(active),release(candidate)
    original=order(boot_order)
    current,target=bootnum(current_entry),bootnum(candidate_entry)
    if verified is not True or healthy is not True:
        raise ValueError('firma/almacenamiento sin confirmar')
    if pending is not False or boot_next is not None:
        raise ValueError('otra transaccion o BootNext pendiente')
    if current not in original or target in original or current==target:
        raise ValueError('entrada de recuperacion ausente o candidato no exclusivo')
    if old['profile']!=new['profile']:raise ValueError('no cambiar de perfil en A/B')
    if old['kernel_release']==new['kernel_release']:
        raise ValueError('se necesita kernel_release unico: el init busca EROFS por uname -r')
    needed=new['kernel_bytes']+new['system_bytes']+HEADROOM
    if type(free_bytes) is not int or free_bytes<needed:
        raise ValueError('espacio insuficiente conservando imagen anterior')
    return dict(schema=1,phase='staged',old=old,new=new,current=current,target=target,
                original_order=list(original),
                trial_order=[current,*[x for x in original if x!=current]],
                requested_boot_next=target,required_bytes=needed,
                candidate_kernel='EFI/ULTRA/ULTRA-'+new['kernel_release']+'.EFI',
                candidate_system='ULTRA/sistema-'+new['kernel_release']+'.erofs',
                writes_performed=False)


def evaluate(state,boot_current,kernel_release,boot_next,checks):
    """Decide on a later boot; never infer success from starting PID 1."""
    if state.get('schema')!=1 or state.get('phase')!='staged':
        raise ValueError('estado de prueba invalido')
    old,new=release(state['old']),release(state['new'])
    current,target=bootnum(state['current']),bootnum(state['target'])
    original=order(state['original_order'])
    if current not in original or target in original:raise ValueError('estado EFI incoherente')
    actual=bootnum(boot_current)
    if boot_next is not None:
        bootnum(boot_next)
        return dict(action='hold',reason='BootNext aun pendiente; no promover',writes_performed=False)
    if actual==target and kernel_release==new['kernel_release']:
        if not isinstance(checks,dict) or any(checks.get(k) is not True for k in CHECKS):
            return dict(action='hold',reason='falta confirmacion de salud y sesion grafica',writes_performed=False)
        return dict(action='promote',boot_order=[target,current,*[x for x in original if x!=current]],
                    keep_previous=True,writes_performed=False)
    if actual==current and kernel_release==old['kernel_release']:
        return dict(action='rollback',boot_order=list(original),keep_candidate=True,writes_performed=False)
    return dict(action='hold',reason='arranque no identificado; no tocar EFI',writes_performed=False)
