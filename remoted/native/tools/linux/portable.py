"""Exercise a packaged Linux client on a *dedicated* Xvfb display as a normal user.

The app, GIO and the private D-Bus session see only the temporary account.
The socket probe is intentionally not Ming and must never receive any data.
"""
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import uuid

from Xlib import X, display
import smoke


DESKTOP = 'com.lazycat.neko.terminal-portable.desktop'


def launch(program, cold=False):
    request = str(uuid.uuid4())
    uri = 'neoko-terminal://open/v1/' + request
    with socket.socket(socket.AF_UNIX) as server:
        server.bind('\0ming.neko.' + request)
        server.listen(1)
        server.settimeout(6)
        process = subprocess.Popen([program, uri] if cold else ['gio', 'open', uri])
        try:
            with server.accept()[0] as conn:
                conn.settimeout(2)
                assert conn.recv(1) == b'', 'unexpected data sent to an unverified peer'
            if not cold:
                assert process.wait(timeout=5) == 0, 'GIO open failed'
            return process
        except BaseException:
            stop(process)
            raise


def stop(process):
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def focus():
    smoke.win = smoke.wait_for(smoke.window, 'no GTK window', timeout=12)
    smoke.win.set_input_focus(X.RevertToParent, X.CurrentTime)
    smoke.dpy.sync()
    time.sleep(1)


def test(program):
    smoke.SHOTS = None
    smoke.dpy = display.Display()
    assert not smoke.window(), 'refusing to use an existing window'
    smoke.home = Path.home()
    desktop = smoke.home / '.local/share/applications' / DESKTOP
    process = subprocess.Popen([program])
    try:
        focus()
        assert not desktop.exists(), 'registered without confirmation'
        # Registration is opt-in, including on the first launch (1100 x 760 window).
        smoke.press('Control_L', 'comma')
        time.sleep(.5)
        smoke.click(147, 395)  # Settings -> Ming integration
        time.sleep(.25)
        assert not desktop.exists(), 'opening integration settings changed the default'
        smoke.click(450, 262)  # Register for this user
        smoke.wait_for(desktop.exists, 'missing user desktop entry')
        assert f'Exec="{program}" %u' in desktop.read_text()
        time.sleep(.4)
        smoke.press('Escape')
        time.sleep(.4)
        smoke.line('echo $$ > before; stty size > grid')
        pid = smoke.read('before')
        launch(program)
        assert process.poll() is None
        smoke.line('echo $$ > after; stty size > again')
        assert smoke.read('after') == pid and smoke.read('grid') == smoke.read('again')
    finally:
        stop(process)
    process = launch(program, cold=True)
    try:
        focus()
        smoke.line('echo ready > cold')
        assert smoke.read('cold') == 'ready'
    finally:
        stop(process)
    print('PASS: user registration, GIO warm link, cold link, same PTY and grid')


if __name__ == '__main__':
    if os.environ.get('NEKO_ISOLATED_XVFB') != '1' or os.geteuid() == 0:
        sys.exit('Use a dedicated Xvfb display as an ordinary user (NEKO_ISOLATED_XVFB=1)')
    if len(sys.argv) == 3 and sys.argv[1] == '--isolated':
        home = Path.home()
        token = os.environ.get('NEKO_TEST_MARKER')
        if (not token or Path.cwd() != home or os.getenv('XDG_RUNTIME_DIR') != str(home)
                or (home / '.neko-isolated').read_text() != token):
            sys.exit('Missing private test environment')
        (home / '.neko-isolated').unlink()
        test(Path(sys.argv[2]))
    else:
        program = Path(sys.argv[1]).resolve(strict=True)
        assert program.name == 'neko-terminal'
        with tempfile.TemporaryDirectory() as tmp:
            token = str(uuid.uuid4())
            (Path(tmp) / '.neko-isolated').write_text(token)
            shell = Path(tmp) / 'shell'
            shell.write_text('#!/bin/sh\nexport PS1="neko $ "\nexec /bin/sh -i\n')
            shell.chmod(0o700)
            env = {k: os.environ[k] for k in ('DISPLAY', 'XAUTHORITY', 'FONTCONFIG_FILE',
                   'XDG_DATA_DIRS', 'GSK_RENDERER', 'LD_LIBRARY_PATH') if k in os.environ}
            env.update(NEKO_TEST_MARKER=token, HOME=tmp, XDG_RUNTIME_DIR=tmp, SHELL=str(shell), PATH='/usr/bin:/bin',
                       NEKO_ISOLATED_XVFB='1', GDK_BACKEND='x11', GTK_THEME='Adwaita',
                       LANG='C.UTF-8', GTK_A11Y='none')
            if 'NEKO_HOST_LIBS' in os.environ:
                env['LD_LIBRARY_PATH'] = os.environ['NEKO_HOST_LIBS']
            subprocess.run(['dbus-run-session', '--', sys.executable, Path(__file__).resolve(),
                            '--isolated', program], env=env, cwd=tmp, check=True)
