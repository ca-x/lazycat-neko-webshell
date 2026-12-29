"""Exercise the actual Linux NSH GTK host, a PTY per pane and hardware keys.

Run in a *dedicated* Xvfb display, never on the user's desktop. See README.
Requires python-xlib and Pillow. Uses only temporary app data and a POSIX shell
without any login or RC scripts. No LightOS or external device. Only --chat
uses networking, with a mock provider listening on an ephemeral loopback port.
"""
import argparse
import os
from pathlib import Path
import subprocess
import tempfile
import time

from PIL import Image
from Xlib import X, XK, display
from Xlib.ext import xtest
from Xlib.protocol import event


ROOT = Path(__file__).resolve().parents[2]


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


def press(*names, delay=.018):
    keys = [dpy.keysym_to_keycode(XK.string_to_keysym(name)) for name in names]
    assert all(keys), names
    for code in keys:
        xtest.fake_input(dpy, X.KeyPress, code)
    for code in reversed(keys):
        xtest.fake_input(dpy, X.KeyRelease, code)
    dpy.sync()
    time.sleep(delay)


def click(x, y):
    xtest.fake_input(dpy, X.MotionNotify, x=x, y=y)
    xtest.fake_input(dpy, X.ButtonPress, 1)
    xtest.fake_input(dpy, X.ButtonRelease, 1)
    dpy.sync()
    time.sleep(.12)


def double_click(x, y):
    xtest.fake_input(dpy, X.MotionNotify, x=x, y=y)
    for _ in range(2):
        xtest.fake_input(dpy, X.ButtonPress, 1)
        xtest.fake_input(dpy, X.ButtonRelease, 1)
        dpy.sync()
        time.sleep(.06)


def drag(x, y, end):
    xtest.fake_input(dpy, X.MotionNotify, x=x, y=y)
    xtest.fake_input(dpy, X.ButtonPress, 1)
    for i in range(1, 7):
        xtest.fake_input(dpy, X.MotionNotify, x=x + (end - x) * i // 6, y=y)
        dpy.sync()
        time.sleep(.05)
    xtest.fake_input(dpy, X.ButtonRelease, 1)
    dpy.sync()
    time.sleep(.25)


def request_close():
    win.send_event(event.ClientMessage(window=win, client_type=dpy.intern_atom('WM_PROTOCOLS'),
        data=(32, [dpy.intern_atom('WM_DELETE_WINDOW'), X.CurrentTime, 0, 0, 0])))
    dpy.sync()


def type_text(command):
    mapping = {':': ('Shift_L', 'semicolon'), '.': ('period',), '/': ('slash',),
               ' ': ('space',), '>': ('Shift_L', 'period'), '$': ('Shift_L', '4'), ';': ('semicolon',)}
    for char in command:
        press(*mapping.get(char, (char,)))


def line(command):
    type_text(command)
    press('Return')
    time.sleep(.18)


def read(name):
    path = home / name
    return wait_for(lambda: path.is_file() and path.read_text().strip(), f'no shell output: {name}')


# Switch centres in the standard 1100pt settings dialog, in registry order.
DEFAULT_TOOLS = (199, 264, 329, 394)  # Files, Pomodoro, noise, Zellij.
AI_CHAT = 459
OPTIONAL_TOOLS = (AI_CHAT, 544, 609)


def disable_default_tools():
    enabled = pixel(970, DEFAULT_TOOLS[0])
    assert enabled[0] > enabled[2] + 60, 'file transfer not enabled'
    assert all(pixel(970, y) == enabled for y in DEFAULT_TOOLS), 'missing default tool'
    assert all(pixel(970, y) != enabled for y in OPTIONAL_TOOLS), 'unexpected optional tool'
    for y in DEFAULT_TOOLS:
        click(980, y)
    return enabled


def chat():
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    import json
    from threading import Thread

    calls = []

    class Provider(BaseHTTPRequestHandler):
        def do_POST(self):
            if self.path != '/v1/chat/completions' or 'Authorization' in self.headers:
                self.send_error(400)
                return
            data = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            calls.append(data)
            self.send_response(200)
            if not data['stream']:
                self.send_header('Content-Type', 'application/json')
                self.end_headers()
                self.wfile.write(b'{"choices":[{"message":{"content":"OK"}}]}')
                return
            self.send_header('Content-Type', 'text/event-stream')
            self.end_headers()
            for text in ('你好，', '小橘终端。'):
                event = {'choices': [{'delta': {'content': text}}]}
                self.wfile.write(('data: ' + json.dumps(event, ensure_ascii=False) + '\n\n').encode())
                self.wfile.flush()
                time.sleep(.45)
            self.wfile.write(b'data: [DONE]\n\n')

    win.set_input_focus(X.RevertToParent, X.CurrentTime)
    dpy.sync()
    shot('start')
    line('echo $$ > first')
    line('echo warning')
    double_click(262, 96)
    shot('chat-selected')
    press('Control_L', 'comma')
    shot('settings')
    click(144, 340)  # Plugins
    shot('plugins')
    disable_default_tools()
    click(980, AI_CHAT)
    shot('chat-enabled')
    press('Escape')
    wait_for(lambda: pixel(900, 600) == (30, 30, 46), 'settings not dismissed')
    time.sleep(.35)  # Let the closing dialog relinquish pointer capture.
    click(66, 704)
    shot('chat-config')
    assert min(pixel(798, 328)) > 180, 'AI configuration did not open'
    with ThreadingHTTPServer(('127.0.0.1', 0), Provider) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            click(530, 328)
            type_text(f'http://127.0.0.1:{server.server_port}/v1')
            shot('chat-url')
            click(344, 497)
            type_text('demo')
            shot('chat-model')
            assert not calls, 'contacted the service before an explicit action'
            click(313, 541)  # Test connection
            wait_for(lambda: len(calls) == 1, 'no test request')
            assert not calls[0]['stream'] and calls[0]['messages'] == [{'role': 'user', 'content': 'Reply with OK.'}]
            shot('chat-test')
            click(786, 526)  # Start conversation
            shot('chat')
            line('hello')
            wait_for(lambda: len(calls) == 2, 'no first turn')
            shot('chat-stream')
            time.sleep(.75)
            shot('chat-complete')
            line('next')
            wait_for(lambda: len(calls) == 3, 'no follow-up')
            turns = [{'role': 'user', 'content': 'hello'}, {'role': 'assistant', 'content': '你好，小橘终端。'},
                     {'role': 'user', 'content': 'next'}]
            for request, expected in zip(calls[1:], [turns[:1], turns], strict=True):
                assert request['model'] == 'demo' and request['stream'] and 'tools' not in request
                assert request['messages'][0]['role'] == 'system' and request['messages'][1:] == expected
                assert 'echo $$' not in str(request) and read('first') not in str(request), 'included PTY contents'
                assert 'warning' not in str(request), 'sent selection without explicit action'
            time.sleep(1)
            shot('chat-second')
            click(318, 584)  # Quote the current selection into the draft.
            shot('chat-quote')
            assert len(calls) == 3, 'quoting the selection sent a request'
            line('why')
            wait_for(lambda: len(calls) == 4, 'no question after quoting the selection')
            assert calls[3]['messages'][-1] == {'role': 'user', 'content': '> warning\nwhy'}, calls[3]['messages'][-1]
            assert 'echo' not in str(calls[3]) and read('first') not in str(calls[3]), 'included unselected text'
            time.sleep(1)
            shot('chat-quoted')
            click(788, 126)  # History
            shot('chat-history')
            click(316, 345)  # Start an independent conversation on the same model.
            shot('chat-fresh')
            click(448, 470)  # Quote visible context, rather than the old selection.
            shot('chat-context')
            assert len(calls) == 4, 'quoting the visible pane sent a request'
            click(776, 512)  # Explicit send.
            wait_for(lambda: len(calls) == 5, 'no context after explicit send')
            messages = calls[4]['messages']
            assert [m['role'] for m in messages] == ['system', 'user'], 'carried history across conversations'
            context = messages[1]['content']
            assert 'echo $$ > first' in context and '> warning' in context, context
            assert read('first') not in context, 'sent non-visible shell state'
            time.sleep(1)
            shot('chat-context-complete')
        finally:
            server.shutdown()
    press('Escape')
    wait_for(lambda: pixel(900, 600) == (30, 30, 46), 'chat not dismissed')
    time.sleep(.35)
    line('echo $$ > kept')
    assert read('first') == read('kept'), 'opening AI Chat changed the PTY'
    print('PASS: GTK AI Chat, loopback model test, isolated conversations, streaming, explicit selection/context and PTY isolation')


def smoke():
    win.set_input_focus(X.RevertToParent, X.CurrentTime)
    dpy.sync()
    shot('start')
    # Double-click the second row's only word in the standard 1100pt layout.
    line('echo clipboard')
    double_click(262, 76)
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
    # Both the toolbar and the empty state replace Tools with the plugin
    # settings page. Escape must return to the PTY, not another dialog.
    click(66, 704)
    shot('tools-light')
    click(698, 306)  # Manage plugins from the default file tool.
    wait_for(lambda: pixel(970, 199)[0] > pixel(970, 199)[2] + 60, 'plugin settings did not appear')
    shot('manage')
    enabled = disable_default_tools()
    press('Escape')
    time.sleep(.35)
    click(66, 704)
    shot('tools-empty')
    assert pixel(410, 416) == enabled, 'no action to enable plugins'
    click(530, 416)
    wait_for(lambda: min(pixel(910, 300)) > 200, 'settings did not replace empty tools')
    shot('manage-empty')
    assert all(pixel(970, y) != enabled for y in DEFAULT_TOOLS + OPTIONAL_TOOLS), 'expected all switches off'
    click(980, 265)  # Re-enable only Pomodoro for the timer check below.
    press('Escape')
    wait_for(lambda: pixel(900, 600) == (30, 30, 46), 'tools and settings stacked')
    press('Control_L', 'comma')
    shot('settings')
    click(902, 210)  # Dark window, independent of terminal colors.
    click(144, 236)  # Fonts
    click(864, 210)  # Maple Mono
    shot('fonts')
    click(150, 283)  # Themes
    shot('themes')
    click(489, 210)
    shot('picker')
    type_text('xuanmo')
    shot('theme')
    press('Return')
    shot('dark-dialog')
    press('Control_L', 'Shift_L', 'w')
    press('Escape')
    wait_for(lambda: pixel(900, 600) == (20, 19, 26), 'Inkstone Xuanmo not visible')
    shot('dismissed')
    assert max(pixel(150, 600)) < 90, 'dark mode not applied'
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
    press('Control_L', 'Shift_L', 'd', delay=.006)
    # Race the native blur. A key may arrive in the new pane or be dropped
    # during focus transfer. It must not prefix the left shell's next line.
    press('x')
    shot('split')
    press('Control_L', 'c')
    time.sleep(.2)
    line('echo $$ > right; stty size > narrow')
    right = read('right')
    assert right != second
    narrow = int(read('narrow').split()[1])
    drag(602, 326, 542)
    shot('resize')
    line('stty size > wider')
    wider = int(read('wider').split()[1])
    assert wider > narrow, 'divider did not resize the right PTY'
    click(290, 280)
    line('echo $$ > left')
    assert read('left') == second, 'clicking an inactive pane did not switch the input sink'
    line('python3 report')
    assert read('waiting') == second
    click(750, 280)
    (home / 'show').touch()
    shot('agent-report')
    line('echo $$ > typing')
    assert read('typing') == right, 'a background program stole focus'
    click(520, 20)  # Explicitly pressing the second tab jumps to its blocked program.
    shot('agent-jump')
    line('continue')
    assert read('response') == 'continue', 'pressing the tab did not target the blocked pane'
    press('Control_L', 'Shift_L', 'j')
    time.sleep(.35)
    press('Control_L', 'Shift_L', 'm')
    shot('maximized')
    line('stty size > full')
    assert int(read('full').split()[1]) > wider
    press('Control_L', 'Shift_L', 'm')
    shot('restored-split')
    line('stty size > split')
    assert int(read('split').split()[1]) == wider
    click(960, 20)  # Terminal actions -> find
    shot('menu')
    click(767, 301)
    time.sleep(.3)
    type_text('echo')
    shot('find')
    press('Escape')
    time.sleep(.3)
    press('Control_L', 'Shift_L', 'p')
    shot('promoted')
    line('echo $$ > promoted')
    assert read('promoted') == right, 'moving a pane restarted or retargeted its PTY'
    press('Control_L', 'Shift_L', 'w')
    wait_for(lambda: not Path('/proc', right).exists(), 'closed pane leaked a child')
    click(66, 590)  # Tools -> native Pomodoro (only enabled tool).
    shot('tools')
    idle = pixel(343, 454)
    assert idle[0] > 170 and idle[0] > idle[2], 'missing start button'
    click(480, 454)
    shot('timer')
    press('Escape')
    shot('timer-sidebar')
    click(66, 590)
    shot('timer-running')
    assert pixel(343, 454) != idle, 'closing tools discarded the running timer'
    click(480, 404)
    shot('timer-stopped')
    assert pixel(343, 454) == idle, 'failed to stop a running timer'
    press('Escape')
    time.sleep(.35)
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
    print(f'PASS: independent PTYs, cwd, resize {before} -> {after}, Ctrl+C, clipboard, split/resize/promote, OSC 7501 jump, Rutis timer, focus, exit and close')


if __name__ == '__main__':
    if os.environ.get('NEKO_ISOLATED_XVFB') != '1':
        raise SystemExit('Use a dedicated Xvfb display (NEKO_ISOLATED_XVFB=1)')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--chat', action='store_true', help='test native AI Chat against a local model stub')
    parser.add_argument('--package', type=Path, help='run the unpacked neko-terminal executable instead of a debug host')
    parser.add_argument('shots', nargs='?', type=Path)
    args = parser.parse_args()
    SHOTS = args.shots
    dpy = display.Display()
    assert not window(), 'refusing to send keys to an existing window'
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        (home / 'work').mkdir()
        (home / 'report').write_text(r'''
import os, time
from pathlib import Path
Path('waiting').write_text(str(os.getppid()))
for _ in range(250):
    if Path('show').exists():
        break
    time.sleep(.02)
print('\x1b]7501;state=blocked:kind=permission:app=codex:id=a\x07', flush=True)
Path('response').write_text(input())
print('\x1b]7501;state=clear\x07', flush=True)
''')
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
        (home / 'run').mkdir(mode=0o700)
        env.update(XDG_RUNTIME_DIR=str(home / 'run'), XDG_CONFIG_HOME=str(home / 'config'),
                   XDG_DATA_HOME=str(home / 'data'), XDG_CACHE_HOME=str(home / 'cache'),
                   XDG_STATE_HOME=str(home / 'state'), GSETTINGS_BACKEND='memory')
        if args.package:
            command = [args.package.resolve(strict=True)]
        else:
            host, = (ROOT / 'target/debug').glob('*-linux-host')
            command = [host, '--bundle', ROOT / '.nsh/out/bundle.nshc', '--data-dir', home / 'data']
        proc = subprocess.Popen(command, env=env, cwd=home)
        try:
            win = wait_for(window, 'no NSH GTK window', timeout=20)
            (chat if args.chat else smoke)()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
