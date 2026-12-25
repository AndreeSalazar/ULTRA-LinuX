#!/usr/bin/python3
# SPDX-License-Identifier: GPL-2.0-only
"""Run as guest UID 1000; no changes to the existing user's home."""
import os, tempfile, runpy, tomllib
from pathlib import Path
with tempfile.TemporaryDirectory() as directory:
    os.environ['HOME']=directory
    home=Path(directory)
    own=home/'.config/alacritty/alacritty.toml'
    own.parent.mkdir(parents=True)
    own.write_text('# personal\n')
    app=runpy.run_path('/usr/local/bin/ultra-personalizar')
    out=home/'.config/ultra/terminal-alacritty.toml'
    for accent in ('#ff2a4f','#5ad8ff'):
        app['terminal_acento'](accent)
        cfg=tomllib.loads(out.read_text())
        assert cfg['colors']['selection']['background']==accent
        assert cfg['colors']['cursor']['cursor']==accent
        assert cfg['colors']['bright']['blue']=='#5ad8ff'
        assert own.read_text()=='# personal\n'
    css=Path('/etc/ultra/waybar.css').read_text()
    changed=app['recolorear'](css,'#ff2a4f')
    assert '#5ad8ff' not in changed and 'rgba(90, 216, 255,' not in changed
    assert '#ff2a4f' in changed and 'rgba(255, 42, 79,' in changed
    assert 'font-size: 23px' in css
    assert not (home/'.config/foot').exists()
print('ACENTO-RUST-OK')
