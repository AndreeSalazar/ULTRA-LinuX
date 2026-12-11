#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Pruebas del buscador sobre archivos temporales de Linux."""
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch


APP = Path(__file__).resolve().parents[1] / 'src/rootfs/bin/ultra-buscar-archivos'
app = runpy.run_path(str(APP))
search, read_text, label = app['search'], app['read_text'], app['label']


class BuscarArchivos(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / 'Documentos').mkdir()
        self.doc = self.root / 'Documentos' / 'Informe Cafe\u0301.txt'
        self.doc.write_text('Encabezado\nLínea de PRUEBA\n', encoding='utf-8')

    def test_busqueda_por_nombre_y_contenido(self):
        self.assertEqual(search(self.root, 'CAFÉ'), ([self.doc], 0, False))
        self.assertEqual(search(self.root, 'línea de prueba', content=True), ([self.doc], 0, False))
        self.assertEqual(search(self.root, 'encabezado'), ([], 0, False))

    def test_ocultos_enlaces_y_archivos_especiales(self):
        hidden = self.root / '.oculto'
        hidden.mkdir()
        secret = hidden / 'café.txt'
        secret.touch()
        (self.root / 'café-enlace').symlink_to(self.doc)
        (self.root / 'ciclo').symlink_to(self.root, target_is_directory=True)
        pipe = self.root / 'café-fifo'
        os.mkfifo(pipe)
        self.assertEqual(search(self.root, 'café')[0], [self.doc])
        self.assertEqual(set(search(self.root, 'café', hidden=True)[0]), {self.doc, secret})
        with self.assertRaises(ValueError):
            read_text(pipe, 100, preview=True)

    def test_binarios_codificacion_y_limites(self):
        (self.root / 'binario').write_bytes(b'prueba\0binario')
        (self.root / 'ilegible').write_bytes(b'prueba\xff')
        with (self.root / 'grande').open('wb') as stream:
            stream.truncate(1024 * 1024 + 1)
        self.assertEqual(search(self.root, 'prueba', content=True), ([self.doc], 3, False))
        with patch.dict(search.__globals__, MAX_RESULTS=0):
            self.assertEqual(search(self.root, 'café'), ([], 0, True))
        with patch.dict(search.__globals__, MAX_ENTRIES=0):
            self.assertEqual(search(self.root, 'café'), ([], 0, True))

    def test_previsualizacion_corta_sin_romper_utf8(self):
        self.doc.write_bytes('aéz'.encode('utf-8-sig'))
        self.assertEqual(read_text(self.doc, 5, preview=True), ('a', True))
        self.assertEqual(read_text(self.doc, 100, preview=True), ('aéz', False))
        self.assertEqual(label('uno\ndos\ttres'), r'uno\ndos\ttres')

    def test_utf16_de_windows_se_puede_leer_y_buscar(self):
        self.doc.write_bytes('Texto de Windows á'.encode('utf-16'))
        self.assertEqual(read_text(self.doc, 100, preview=True), ('Texto de Windows á', False))
        self.assertEqual(search(self.root, 'WINDOWS á', content=True)[0], [self.doc])

    def test_mayores_archivos_se_ordenan_por_bloques_asignados(self):
        short = self.root / 'pequeño'
        long = self.root / 'grande'
        sparse = self.root / 'hueco'
        short.write_bytes(bytes(8192))
        long.write_bytes(bytes(32768))
        with sparse.open('wb') as stream:
            stream.truncate(1024**3)
        with patch.dict(search.__globals__, LARGE_FILE=4096, MAX_RESULTS=2):
            self.assertEqual(search(self.root, '', large=True)[0], [long, short])

    def test_papelera_excluye_respaldos_y_enlaces(self):
        check = app['personal_file']
        backup = self.root / 'respaldos/antiguo.tar'
        backup.parent.mkdir()
        backup.touch()
        link = self.doc.with_name('enlace')
        link.symlink_to(self.doc)
        with patch.dict(check.__globals__, PERSONAL=self.root):
            self.assertTrue(check(self.doc))
            self.assertFalse(check(backup))
            self.assertFalse(check(link))


if __name__ == '__main__':
    unittest.main(verbosity=2)
