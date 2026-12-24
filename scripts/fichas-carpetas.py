#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Genera la tabla de fichas del museo para ULTRA Carpetas (SUPER GRAFO).

Lee las fuentes del museo (docs/museo-ub.json, Museo/catalogo.json y el triangulo
Seguridad / Rendimiento / Elegancia de Museo/triangulo.json) y escribe
build/fichas-carpetas-ultra.rs. No toca la importacion privada y no compila ni ejecuta ningun caso: solo copia
textos. `--comprobar` falla si el archivo generado no coincide con los catalogos.
"""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# SUPER GRAFO's current fichas belong to its own repo; never overwrite the import.
SALIDA = ROOT / 'build/fichas-carpetas-ultra.rs'


def rust(s):
    return '"' + s.replace('\\', '\\\\').replace('"', '\\"').replace('\n', ' ') + '"'


def fichas():
    ub = json.loads((ROOT / 'docs/museo-ub.json').read_text(encoding='utf-8'))
    nuevo = json.loads((ROOT / 'Museo/catalogo.json').read_text(encoding='utf-8'))
    triangulo = json.loads((ROOT / 'Museo/triangulo.json').read_text(encoding='utf-8'))
    ejes = triangulo['ejes']
    salida = []
    for p in ub['piezas']:
        fuente = ub['fuentes'][p['fuente']]
        salida.append(dict(id=p['id'], lenguaje='C', clase=p['clase'], titulo=p['titulo'], regla=p['causa'],
                           control=p['alternativa'], limite=p['limite'], referencia=f"{fuente['titulo']}, {p['clausula']}",
                           url=fuente['url'], pagina='docs/MUSEO-UB.md#' + p['id'].lower()))
    for p in nuevo['piezas']:
        salida.append(dict(id=p['id'], lenguaje=p['lenguaje'], clase=p['clase'], titulo=p['titulo'], regla=p['regla'],
                           control=p['control'], limite=p['limite'], referencia=p['seccion'], url=p['fuente'],
                           pagina='Museo/README.md#' + p['id'].lower()))
    # El eje del triangulo: Seguridad por defecto; las excepciones, con su motivo.
    for f in salida:
        e = ejes.get(f['id'])
        f['eje'], f['motivo_eje'] = (e['eje'], e['motivo']) if e else ('SEGURIDAD', 'Comportamiento indefinido o contrato roto: puede corromper memoria o dar un resultado falso.')
    for p in triangulo['piezas']:
        salida.append(dict(id=p['id'], lenguaje=p['lenguaje'], clase=p['clase'], titulo=p['titulo'], regla=p['regla'],
                           control=p['control'], limite=p['limite'], referencia=p['referencia'], url=p['url'],
                           pagina='Museo/triangulo.json', eje=p['eje'],
                           motivo_eje=p.get('motivo_eje', 'Guia para revisar, no un fallo.')))
    if any(f['eje'] not in ('SEGURIDAD', 'RENDIMIENTO', 'ELEGANCIA') for f in salida):
        raise SystemExit('eje desconocido')
    if set(ejes) - {f['id'] for f in salida}:
        raise SystemExit('un eje apunta a una ficha que no existe')
    ids = [f['id'] for f in salida]
    if len(ids) != len(set(ids)):
        raise SystemExit('ids repetidos entre los catalogos')
    return salida


def generar():
    lineas = ['// SPDX-License-Identifier: GPL-2.0-only',
              '//! GENERADO por scripts/fichas-carpetas.py desde docs/museo-ub.json, Museo/catalogo.json y Museo/triangulo.json.',
              '//! No editar a mano: cambiar el catalogo y volver a generar (`--comprobar` lo exige).',
              '',
              '/// Una ficha del museo: lo que se ensena al detectar su patron.',
              '#[derive(Debug, Clone, Copy, PartialEq, Eq)]',
              'pub struct Ficha {',
              '    pub id: &\'static str,',
              '    /// "C", "C++", "ASM" o "Rust".',
              '    pub lenguaje: &\'static str,',
              '    pub clase: &\'static str,',
              '    pub titulo: &\'static str,',
              '    pub regla: &\'static str,',
              '    /// La alternativa o el control valido.',
              '    pub control: &\'static str,',
              '    pub limite: &\'static str,',
              '    pub referencia: &\'static str,',
              '    pub url: &\'static str,',
              '    /// Donde leerla en el repositorio.',
              '    pub pagina: &\'static str,',
              '    /// Del triangulo: "SEGURIDAD", "RENDIMIENTO" o "ELEGANCIA".',
              '    pub eje: &\'static str,',
              '    /// Por que es de ese eje.',
              '    pub motivo_eje: &\'static str,',
              '}',
              '',
              'pub const FICHAS: &[Ficha] = &[']
    for f in fichas():
        campos = ', '.join(f'{k}: {rust(v)}' for k, v in f.items())
        lineas.append(f'    Ficha {{ {campos} }},')
    lineas += ['];', '']
    return '\n'.join(lineas)


def main():
    a = argparse.ArgumentParser(description=__doc__)
    a.add_argument('--comprobar', action='store_true', help='fallar si fichas.rs no esta al dia')
    args = a.parse_args()
    texto = generar()
    if args.comprobar:
        actual = SALIDA.read_text(encoding='utf-8') if SALIDA.exists() else ''
        if actual != texto:
            raise SystemExit(f'{SALIDA.relative_to(ROOT)} no esta al dia: python scripts/fichas-carpetas.py')
        print(f'ok: {texto.count("Ficha {") - 1} fichas al dia')
        return
    SALIDA.parent.mkdir(parents=True, exist_ok=True)
    SALIDA.write_text(texto, encoding='utf-8')
    print(f'escrito {SALIDA.relative_to(ROOT)}')


if __name__ == '__main__':
    main()
