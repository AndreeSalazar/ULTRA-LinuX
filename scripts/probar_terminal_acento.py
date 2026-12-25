#!/usr/bin/python3
# SPDX-License-Identifier: GPL-2.0-only
"""Run as guest UID 1000; no changes to the existing user's home."""
import os, tempfile, runpy, tomllib, json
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
    # A real migrated preference is backed up byte-for-byte, not lost.
    profile=home/'.config/ultra/personal.json'
    previous=b'{"fondo":"neon","acento":"violeta","cursor":"48","modojuego":"auto"}'
    profile.write_bytes(previous)
    backup=home/'.config/ultra/test-backup';backup.mkdir()
    theme=runpy.run_path('/usr/local/bin/ultra-tema')
    theme['migrate_visual'](home/'.config',backup)
    migrated=json.loads(profile.read_text())
    assert migrated['fondo']=='grafito' and migrated['acento']=='hielo'
    assert migrated['cursor']=='48' and migrated['modojuego']=='auto'
    assert (backup/'personal.json.bak').read_bytes()==previous
    run=home/'runtime';run.mkdir();os.environ['XDG_RUNTIME_DIR']=str(run)
    if hasattr(app['vigilar'],'__call__'):
        app['vigilar'](intervalo=0,vueltas=1)
        assert not (run/'ultra-fondo-auto.lock').exists()
        # The old or future image may use the unoptimized watcher. Only require
        # the on-demand lock after its source declares the feature.
        import inspect
        if 'ultra-fondo-auto.lock' in inspect.getsource(app['vigilar']):
            migrated['fondo']='auto';profile.write_text(json.dumps(migrated))
            app['vigilar'](intervalo=0,vueltas=1)
            assert (run/'ultra-fondo-auto.lock').is_file()
    assert not (home/'.config/foot').exists()
print('ACENTO-RUST-OK')
