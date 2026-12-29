"""One write-only transfer, appended to the fd-scoped remoted Files library.

The private pipe accepts one header, base64 chunks, then a literal commit.
EOF at any point is cancellation. No caller chooses an operation or a root.
"""

INBOX = "MingUploads"


def request():
    line = sys.stdin.buffer.readline(MAX_LINE + 1)
    if not line or len(line) > MAX_LINE or not line.endswith(b"\n"):
        raise EOFError
    return line[:-1]


def login_home():
    path = os.environ["HOME"]
    if not path.startswith("/") or path == "/":
        raise ValueError
    # Never follow a symlink, including the ancestors of the login home.
    root = os.open("/", os.O_RDONLY | DIRECTORY)
    try:
        return directory(root, parts(path[1:]))
    finally:
        os.close(root)


def check_inbox(fs):
    # Recheck the visible name even if the login home itself was replaced.
    home = login_home()
    try:
        info = os.fstat(fs.root)
        if (os.fstat(home).st_uid != os.geteuid() or info.st_uid != os.geteuid()
                or stat.S_IMODE(info.st_mode) != 0o700
                or not os.path.samestat(info, os.stat(INBOX, dir_fd=home, follow_symlinks=False))):
            raise PermissionError
    finally:
        os.close(home)


def receive(fs):
    check_inbox(fs)
    fs.stage = staging(fs.root)
    if mount_id(fs.stage) != mount_id(fs.root):
        raise PermissionError
    emit(dict(fs.identity(), path=os.path.join(os.environ["HOME"], INBOX)))
    header = json.loads(request())
    name = header["name"]
    size = header["size"]
    if parts(name) != [name] or "\\" in name or size > 64 * 1024**2:
        raise ValueError
    check_inbox(fs)
    token = fs.run({"action": "upload", "path": name, "size": size,
                    "sha256": header["sha256"], "overwrite": False})["transfer"]
    offset = 0
    while offset < size:
        emit(offset)
        offset = fs.run({"action": "chunk", "transfer": token, "offset": offset,
                         "data": request().decode("ascii")})["offset"]
    # Flush slow writes before the provider revalidates the explicit commit.
    part = fs.uploads[token]
    os.fsync(part["fd"])
    emit(offset)
    if request() != b"commit":
        raise ValueError
    check_inbox(fs)
    if not os.path.samestat(os.fstat(part["fd"]), os.stat(
            part["temp"], dir_fd=fs.stage, follow_symlinks=False)):
        raise PermissionError
    emit(fs.run({"action": "commit", "transfer": token})["sha256"])


def inbox():
    uid, gid = map(int, sys.argv[1:])
    if (not uid or not gid or os.getresuid() != (uid,) * 3 or os.getresgid() != (gid,) * 3):
        raise PermissionError
    os.umask(0o077)
    home = login_home()
    try:
        if os.fstat(home).st_uid != uid:
            raise PermissionError
        try:
            os.mkdir(INBOX, 0o700, dir_fd=home)
        except FileExistsError:
            pass
        # Files opens the final component O_DIRECTORY | O_NOFOLLOW.
        fs = Files("/proc/self/fd/" + str(home) + "/" + INBOX, False)
    finally:
        os.close(home)
    try:
        receive(fs)
    except EOFError:
        pass
    finally:
        fs.close()


inbox()
