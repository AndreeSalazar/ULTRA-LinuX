#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""The Onix shell's static configuration and actual theme-generation entry point.
No compositor, GPU, network, user configuration or physical volume is opened.
"""
import ast
import configparser
import json
import os
from pathlib import Path
import runpy
import sys
import unittest
from unittest.mock import patch
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
DESKTOP = ROOT / "src/rootfs/desktop"
PERSONAL = ROOT / "src/rootfs/bin/ultra-personalizar"

class Onix(unittest.TestCase):
    def test_waybar_static_and_actions(self):
        bars = json.loads((DESKTOP / "waybar.jsonc").read_text(encoding="utf-8"))
        hud, dock = bars
        self.assertEqual([hud["name"], dock["name"]], ["hud", "dock"])
        self.assertEqual((hud["position"], dock["position"]), ("top", "bottom"))
        self.assertEqual(hud["custom/apps"]["on-click"], "ultra-centro apps")
        self.assertEqual(hud["hyprland/workspaces"]["persistent-workspaces"]["*"], list(range(1, 10)))
        self.assertEqual(hud["custom/logout"]["on-click"], "ultra-sesion-control menu")
        self.assertEqual(len(dock["modules-center"]), 9)
        self.assertEqual(dock["custom/games"]["on-click"], "ultra-juegos menu")
        self.assertTrue(dock["exclusive"])
        css = (DESKTOP / "waybar.css").read_text(encoding="utf-8")
        self.assertEqual(css.count("{"), css.count("}"))
        self.assertIn("#5ad8ff", css)
        self.assertIn("#c7b5ed", css)
        self.assertNotIn("@keyframes", css)
        self.assertNotIn("animation:", css)

    def test_mako_preserves_notice_contract(self):
        txt = (DESKTOP / "mako.conf").read_text(encoding="utf-8")
        self.assertIn('on-notify=exec ultra-personalizar sonar aviso', txt)
        self.assertIn('[urgency=critical]\nborder-color=#ff2a4fff\ndefault-timeout=0', txt)
        self.assertIn('[mode=do-not-disturb]\ninvisible=1', txt)
        self.assertIn('[mode=do-not-disturb urgency=critical]\ninvisible=0', txt)
        config = configparser.ConfigParser(interpolation=None)
        config.read(DESKTOP / "fuzzel.ini", encoding="utf-8")
        self.assertEqual(config["main"]["icon-theme"], "ULTRA-Nucleo")
        self.assertEqual(config["main"]["icons-enabled"], "yes")
        self.assertEqual(config["border"]["radius"], "14")

    def test_personalized_theme_generation_preserves_layout_and_accent(self):
        ast.parse(PERSONAL.read_text(encoding="utf-8"))
        if os.name == "nt":
            with patch.dict(sys.modules, {"fcntl": SimpleNamespace()}):
                entry = runpy.run_path(str(PERSONAL))
        else:
            entry = runpy.run_path(str(PERSONAL))
        g = entry["generar"].__globals__
        written = {}
        g["ETC"] = DESKTOP
        g["TEMA"] = Path("/fixture")
        g["carpeta_segura"] = lambda path: None
        g["escribir"] = lambda path, text: written.__setitem__(path.name, text)
        state = dict(entry["DEFECTO"], acento="violeta", posicion="abajo",
                     dock="visible", efectos="reducidos")
        entry["generar"](state)
        hud, dock = json.loads(written["waybar.jsonc"])
        self.assertEqual(hud["position"], "bottom")
        self.assertEqual(dock["position"], "top")
        self.assertIn("#c03bff", hud["cpu"]["format"])
        self.assertIn("outer-margin=96,0,56", written["mako.conf"])
        self.assertNotIn("@keyframes", written["waybar.css"])
        line = next(l for l in written["waybar.css"].splitlines() if l.startswith("window#waybar.hud > box"))
        self.assertIn("border-top: 2px solid", line)
        self.assertNotIn("border-bottom", line)
        self.assertIn("c03bffff", written["fuzzel.ini"])

    def test_launcher_preserves_custom_config(self):
        if os.name == "nt":
            with patch.dict(sys.modules, {"fcntl": SimpleNamespace()}):
                entry = runpy.run_path(str(PERSONAL))
        else:
            entry = runpy.run_path(str(PERSONAL))
        from tempfile import TemporaryDirectory
        g = entry["config_lanzador"].__globals__
        with TemporaryDirectory() as folder, patch.dict(os.environ, {"XDG_CONFIG_HOME": folder}):
            base = Path(folder)
            g["ETC"] = DESKTOP
            g["TEMA"] = base / "tema"
            self.assertEqual(entry["config_lanzador"](False), DESKTOP / "fuzzel.ini")
            custom = base / "fuzzel/fuzzel.ini"
            custom.parent.mkdir()
            custom.write_text("[main]\nfont=MyFont\n")
            self.assertIsNone(entry["config_lanzador"](False))
            self.assertEqual(custom.read_text(), "[main]\nfont=MyFont\n")
            generated = base / "tema/fuzzel.ini"
            generated.parent.mkdir()
            generated.write_text("generated")
            self.assertEqual(entry["config_lanzador"](True), generated)


    def test_native_focus_and_window_controls(self):
        lua = (DESKTOP / "hyprland.lua").read_text(encoding="utf-8")
        self.assertIn('name = "ultra-onix-foco", match = { focus = true }', lua)
        self.assertIn('border_color = "rgba(e9ba55ff)"', lua)
        self.assertIn('tag = "ultra-relacionada", focus = false', lua)
        self.assertIn('border_inactive = { colors = {"rgba(5ad8ffff)", "rgba(c7b5edff)"}', lua)
        self.assertIn('gradients = false', lua)
        self.assertIn('hl.bind("SUPER + CTRL + Y", hl.dsp.window.tag', lua)
        self.assertIn('hl.bind("SUPER + F12", hl.dsp.window.fullscreen({ mode = "maximized", action = "toggle" }))', lua)
        self.assertIn('hl.bind("SUPER + ALT + F11", hl.dsp.window.fullscreen({ mode = "fullscreen", action = "toggle" }))', lua)
        self.assertIn('hl.bind("SUPER + F11", hl.dsp.exec_cmd("ultra-diagnostico-juego iniciar"))', lua)
        self.assertNotIn('hl.plugin', lua)
        self.assertNotIn('hl.timer', lua)
        hud = json.loads((DESKTOP / "waybar.jsonc").read_text(encoding="utf-8"))[0]
        for key, mode in (("custom/maximizar", "maximized"), ("custom/pantalla-completa", "fullscreen")):
            self.assertIn(key, hud["modules-left"])
            self.assertEqual(hud[key]["on-click"], "hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = \"" + mode + "\", action = \"toggle\" })'")
            self.assertNotIn("exec", hud[key])  # static icons; no watcher


if __name__ == "__main__":
    unittest.main()
