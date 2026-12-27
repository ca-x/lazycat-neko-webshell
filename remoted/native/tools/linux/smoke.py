"""Exercise the actual Linux NSH GTK host, a PTY per tab and hardware keys.

Run in a *dedicated* Xvfb display, never on the user's desktop. See README.
Requires python-xlib and Pillow. Uses only temporary app data and a POSIX shell
without any login or RC scripts. No LightOS, network, or external device.
"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import Image
from Xlib import X, XK, display
from Xlib.ext import xtest
from Xlib.protocol import event


ROOT = Path(__file__).resolve().parents[2]
SHOTS = Path(sys.argv[1]) if len(sys.argv) > 1 else None


def wait_for(probe, message, timeout=8):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = probe()
        if value:
            return value
        time.sleep(.06)
    raise AssertionError(message)


def window():
    return next((w for w in dpy.screen().root.query_tree().children
                 if w.get_attributes().map_state == X.IsViewable and w.get_geometry().width >= 300), None)


def shot(name):
    time.sleep(.45)
    if SHOTS:
        SHOTS.mkdir(parents=True, exist_ok=True)
        g = win.get_geometry()
        data = win.get_image(0, 0, g.width, g.height, X.ZPixmap, 0xffffffff)
        image = Image.frombytes('RGB', (g.width, g.height), data.data, 'raw', 'BGRX')
        image.save(SHOTS / f'{name}.png')


def pixel(x, y):
    raw = win.get_image(x, y, 1, 1, X.ZPixmap, 0xffffffff).data
    return tuple(raw[2::-1])


def press(*names):
    keys = [dpy.keysym_to_keycode(XK.string_to_keysym(name)) for name in names]
    assert all(keys), names
    for code in keys:
        xtest.fake_input(dpy, X.KeyPress, code)
    for code in reversed(keys):
        xtest.fake_input(dpy, X.KeyRelease, code)
    dpy.sync()
    time.sleep(.018)


def click(x, y):
    xtest.fake_input(dpy, X.MotionNotify, x=x, y=y)
    xtest.fake_input(dpy, X.ButtonPress, 1)
    xtest.fake_input(dpy, X.ButtonRelease, 1)
    dpy.sync()
    time.sleep(.12)


def request_close():
    win.send_event(event.ClientMessage(window=win, client_type=dpy.intern_atom('WM_PROTOCOLS'),
        data=(32, [dpy.intern_atom('WM_DELETE_WINDOW'), X.CurrentTime, 0, 0, 0])))
    dpy.sync()


def type_text(command):
    mapping = {' ': ('space',), '>': ('Shift_L', 'period'), '$': ('Shift_L', '4'), ';': ('semicolon',)}
    for char in command:
        press(*mapping.get(char, (char,)))


def line(command):
    type_text(command)
    press('Return')
    time.sleep(.18)


def read(name):
    path = home / name
    return wait_for(lambda: path.is_file() and path.read_text().strip(), f'no shell output: {name}')


def smoke():
    win.set_input_focus(X.RevertToParent, X.CurrentTime)
    dpy.sync()
    shot('start')
    # Double-click the second row's only word in the standard 1100pt layout.
    line('echo clipboard')
    xtest.fake_input(dpy, X.MotionNotify, x=262, y=76)
    for _ in range(2):
        xtest.fake_input(dpy, X.ButtonPress, 1)
        xtest.fake_input(dpy, X.ButtonRelease, 1)
        dpy.sync()
        time.sleep(.06)
    shot('selection')
    press('Control_L', 'Shift_L', 'c')
    type_text('echo ')
    press('Control_L', 'Shift_L', 'v')
    time.sleep(.25)
    line(' > pasted')
    shot('paste')
    assert read('pasted') == 'clipboard', 'terminal selection / paste failed'
    assert pixel(900, 600) == (30, 30, 46), 'incorrect default WebShell palette'
    assert min(pixel(150, 600)) > 180, 'expected a light sidebar before switching appearance'
    press('Control_L', 'comma')
    shot('settings')
    click(660, 297)  # Dark window, independent of terminal colors.
    click(625, 450)  # Maple Mono
    click(470, 372)
    time.sleep(.25)
    type_text('xuanmo')
    shot('theme')
    press('Return')
    shot('dark-dialog')
    press('Control_L', 'Shift_L', 'w')
    press('Escape')
    shot('dismissed')
    assert max(pixel(150, 600)) < 90, 'dark mode not applied'
    assert pixel(900, 600) == (20, 19, 26), 'Inkstone Xuanmo theme not applied'
    line('echo $$ > first; stty size > before')
    shot('first')
    first = read('first')
    before = read('before')
    press('Control_L', 'equal')
    shot('larger')
    line('stty size > zoom')
    zoom = read('zoom')
    assert int(zoom.split()[0]) < int(before.split()[0]), (zoom, before)
    press('Control_L', '0')
    time.sleep(.35)
    line('stty size > reset; cd work; python3 probe')
    assert read('reset') == before
    assert read('work/ready') == 'ready'
    press('Control_L', 'Shift_L', 't')
    shot('next')
    # A background terminal still handles its own live queries. No response
    # should arrive in the foreground shell or be replayed on tab selection.
    (home / 'work/go').touch()
    assert read('work/reply') == 'ok'
    click(525, 20)
    line('echo $$ > second')
    shot('second')
    second = read('second')
    assert first != second, 'shell reused'
    click(320, 20)
    line('echo $$ > clicked')
    assert first == read('work/clicked'), 'clicking a tab did not focus the terminal'
    click(60, 130)
    line('echo $$ > sidebar')
    assert second == read('sidebar'), 'sidebar did not focus the terminal'
    win.configure(width=640, height=460)
    dpy.sync()
    shot('compact')
    click(25, 24)
    shot('drawer')
    press('Control_L', 'Shift_L', 'w')
    press('Control_L', 'Prior')
    press('Control_L', 'Shift_L', 't')
    click(90, 430)
    shot('compact-settings')
    press('Escape')
    shot('compact-dismissed')
    line('echo $$ > compact')
    assert read('compact') == second, 'sidebar or settings changed the active PTY'
    line('stty size > after')
    after = read('after')
    assert all(int(s) < int(b) for s, b in zip(after.split(), before.split())), (after, before)
    press('Control_L', 'Prior')
    shot('back')
    line('echo $$ > again')
    shot('restored')
    assert first == read('work/again'), 'first tab lost its shell or cwd'
    line('sleep 30')
    press('Control_L', 'c')
    line('echo stopped > interrupt')
    assert read('work/interrupt') == 'stopped', 'Ctrl+C not delivered'
    line('exit 7')
    shot('exited')
    press('Control_L', 'Next')
    time.sleep(.35)
    line('echo $$ > remaining')
    assert read('remaining') == second, 'unrelated shell changed after exit'
    win.configure(width=980, height=650)
    dpy.sync()
    shot('wide')
    request_close()
    shot('confirm')
    press('Control_L', 'Shift_L', 'w')
    press('Control_L', 'Prior')
    press('Control_L', 'Shift_L', 't')
    press('Control_L', 'comma')
    press('Escape')
    shot('cancelled')
    line('echo $$ > kept')
    assert read('kept') == second, 'window close cancellation did not restore the PTY'
    press('Control_L', 'Shift_L', 'w')
    shot('closed')
    wait_for(lambda: not Path('/proc', second).exists(), 'closed tab leaked a child')
    request_close()
    proc.wait(timeout=5)
    assert proc.returncode == 0, 'unexpected quit failure'
    print(f'PASS: independent PTYs, cwd, resize {before} -> {after}, Ctrl+C, clipboard, focus, exit and close')


if __name__ == '__main__':
    if os.environ.get('NEKO_ISOLATED_XVFB') != '1':
        sys.exit('Use a dedicated Xvfb display (NEKO_ISOLATED_XVFB=1)')
    dpy = display.Display()
    assert not window(), 'refusing to send keys to an existing window'
    host, = (ROOT / 'target/debug').glob('*-linux-host')
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        (home / 'work').mkdir()
        (home / 'work/probe').write_text(r'''
import os, re, select, termios, time, tty
from pathlib import Path
saved = termios.tcgetattr(0)
try:
    tty.setraw(0)
    Path('ready').write_text('ready')
    for _ in range(250):
        if Path('go').exists():
            break
        time.sleep(.02)
    os.write(1, b'\x1b[6n')
    data = b''
    while len(data) < 32 and b'R' not in data and select.select([0], [], [], 2)[0]:
        data += os.read(0, 32)
    result = 'ok' if re.fullmatch(rb'\x1b\[\d+;\d+R', data) else 'failed'
finally:
    termios.tcsetattr(0, termios.TCSANOW, saved)
Path('reply').write_text(result)
''')
        shell = home / 'shell'
        shell.write_text('#!/bin/sh\nexport PS1="neko $ "\nexec /bin/sh -i\n')
        shell.chmod(0o700)
        env = {key: os.environ[key] for key in ('DISPLAY', 'XAUTHORITY', 'FONTCONFIG_FILE', 'GTK_THEME',
               'XDG_DATA_DIRS', 'GSK_RENDERER', 'LD_LIBRARY_PATH') if key in os.environ}
        if 'NEKO_HOST_LIBS' in os.environ:
            env['LD_LIBRARY_PATH'] = os.environ['NEKO_HOST_LIBS']
        env.update(HOME=tmp, SHELL=str(shell), PATH='/usr/bin:/bin', LANG='C.UTF-8', GDK_BACKEND='x11',
                   GTK_THEME='Adwaita')
        proc = subprocess.Popen([host, '--bundle', ROOT / '.nsh/out/bundle.nshc', '--data-dir', home / 'data'],
                                env=env, cwd=home)
        try:
            win = wait_for(window, 'no NSH GTK window', timeout=20)
            smoke()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
