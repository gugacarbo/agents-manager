# Fixed operation used over a single authenticated SSH session. Inputs arrive only as JSON data.
import base64
import errno
import hashlib
import json
import os
import pwd
import socket
import stat
import sys
import tempfile

LIMIT = 1024 * 1024
MAX_SKILL_AUX_FILES = 64
MAX_SKILL_AUX_FILE_SIZE = 256 * 1024
MAX_SKILL_AUX_TOTAL = 1024 * 1024
MAX_DISCOVER_TOTAL = 4 * 1024 * 1024
ALLOWED_SKILL_ROOTS = (
    (".claude", "skills"),
    (".codex", "skills"),
    (".gemini", "config", "skills"),
    (".gemini", "skills"),
)
FILES = {
    "claude-settings": (".claude", "settings.json"),
    "claude-home": (".claude.json",),
    "claude-nested": (".claude", ".claude.json"),
    "codex-config": (".codex", "config.toml"),
}
account = pwd.getpwuid(os.getuid())
home = account.pw_dir

def reply(value):
    print(json.dumps(value, ensure_ascii=True, separators=(",", ":")), flush=True)

def identity(st):
    return [st.st_dev, st.st_ino, st.st_mode, st.st_uid, st.st_gid]

def xattrs(fd):
    return {name: os.getxattr(fd, name) for name in os.listxattr(fd)}

def metadata(st, attrs):
    h = hashlib.sha256(repr(identity(st)[2:]).encode())
    for key in sorted(attrs):
        val = attrs[key]
        h.update(len(key.encode()).to_bytes(8, 'big')); h.update(key.encode())
        h.update(len(val).to_bytes(8, 'big')); h.update(val)
    return h.hexdigest()

def parent_for(parts):
    fd = os.open(home, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for component in parts[:-1]:
            child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            os.close(fd); fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise

def load(parts):
    parent = parent_for(parts)
    try:
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=parent)
        try:
            st = os.fstat(fd)
            if not stat.S_ISREG(st.st_mode) or st.st_size > LIMIT: raise ValueError('unsupported')
            data = bytearray()
            while len(data) <= LIMIT:
                block = os.read(fd, min(65536, LIMIT + 1 - len(data)))
                if not block: break
                data.extend(block)
            if len(data) > LIMIT: raise ValueError('unsupported')
            text = data.decode('utf-8')
            attrs = xattrs(fd)
            return {"path": os.path.join(home,*parts), "content": text,
                    "sha256": hashlib.sha256(data).hexdigest(), "device": st.st_dev,
                    "inode": st.st_ino, "mode": st.st_mode, "uid": st.st_uid, "gid": st.st_gid,
                    "metadata_hash": metadata(st, attrs)}
        finally: os.close(fd)
    finally: os.close(parent)

def save(parts, expected, content):
    data = content.encode('utf-8')
    if len(data) > LIMIT: raise ValueError('unsupported')
    parent = parent_for(parts)
    tmpname = None
    try:
        source = os.open(parts[-1], os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=parent)
        try:
            st = os.fstat(source)
            if not stat.S_ISREG(st.st_mode): raise ValueError('unsupported')
            current = load(parts)
            if any(current[k] != expected[k] for k in ('path','sha256','device','inode','mode','uid','gid','metadata_hash')): return {"error":"conflict"}
            if identity(st) != [current['device'], current['inode'], current['mode'], current['uid'], current['gid']]: return {"error":"conflict"}
            attrs = xattrs(source)
            # Random name in same directory; O_EXCL and O_NOFOLLOW prevent following links.
            for _ in range(32):
                name = '.agents-manager-' + os.urandom(16).hex()
                try: new = os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=parent); tmpname = name; break
                except FileExistsError: continue
            else: raise OSError('temporary file unavailable')
            try:
                os.fchown(new, st.st_uid, st.st_gid)
                os.fchmod(new, stat.S_IMODE(st.st_mode))
                for name, value in attrs.items(): os.setxattr(new, name, value)
                remaining = data
                while remaining: remaining = remaining[os.write(new, remaining):]
                os.fsync(new)
                fresh = os.fstat(new)
                if (stat.S_IMODE(fresh.st_mode),fresh.st_uid,fresh.st_gid)!=(stat.S_IMODE(st.st_mode),st.st_uid,st.st_gid) or xattrs(new)!=attrs: raise OSError('metadata cannot be preserved')
            finally: os.close(new)
            # Reopen ancestors and target immediately before rename. Noncooperating writers can
            # still race after this check; rename is atomic but is not compare-and-swap.
            checkparent = parent_for(parts)
            try:
                if identity(os.fstat(checkparent))[:2] != identity(os.fstat(parent))[:2]: return {"error":"conflict"}
                check = load(parts)
                if any(check[k] != expected[k] for k in ('path','sha256','device','inode','mode','uid','gid','metadata_hash')): return {"error":"conflict"}
            finally: os.close(checkparent)
            os.rename(tmpname,parts[-1],src_dir_fd=parent,dst_dir_fd=parent); tmpname=None
            try: os.fsync(parent)
            except OSError: return {"error":"unconfirmed"}
            return {"sha256":hashlib.sha256(data).hexdigest()}
        finally: os.close(source)
    finally:
        if tmpname is not None:
            try: os.unlink(tmpname,dir_fd=parent)
            except FileNotFoundError: pass
        os.close(parent)

def open_dir_chain(parts):
    fd = os.open(home, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for component in parts:
            child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise

def read_bytes_at(dir_fd, name, limit):
    fd = os.open(name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=dir_fd)
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode) or st.st_size > limit:
            raise ValueError('unsupported')
        data = bytearray()
        while len(data) <= limit:
            block = os.read(fd, min(65536, limit + 1 - len(data)))
            if not block:
                break
            data.extend(block)
        if len(data) > limit:
            raise ValueError('unsupported')
        return bytes(data)
    finally:
        os.close(fd)

def read_text_file(parts, limit=LIMIT):
    parent = open_dir_chain(parts[:-1])
    try:
        return read_bytes_at(parent, parts[-1], limit).decode('utf-8')
    finally:
        os.close(parent)

def collect_skill_aux(skill_fd, prefix, aux_list, budget, reject_symlinks=False):
    for name in sorted(os.listdir(skill_fd)):
        if prefix == () and name == 'SKILL.md':
            continue
        try:
            lstat = os.lstat(name, dir_fd=skill_fd)
        except OSError:
            continue
        if stat.S_ISLNK(lstat.st_mode):
            if reject_symlinks:
                raise OSError(errno.ELOOP, 'symlink')
            continue
        if stat.S_ISDIR(lstat.st_mode):
            try:
                child_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skill_fd)
            except OSError:
                if reject_symlinks:
                    raise
                continue
            try:
                collect_skill_aux(child_fd, prefix + (name,), aux_list, budget, reject_symlinks)
            finally:
                os.close(child_fd)
        elif stat.S_ISREG(lstat.st_mode):
            if len(aux_list) >= MAX_SKILL_AUX_FILES:
                continue
            if lstat.st_size > MAX_SKILL_AUX_FILE_SIZE or budget[0] + lstat.st_size > MAX_SKILL_AUX_TOTAL:
                continue
            try:
                raw = read_bytes_at(skill_fd, name, MAX_SKILL_AUX_FILE_SIZE)
            except (OSError, ValueError):
                continue
            if budget[0] + len(raw) > MAX_SKILL_AUX_TOTAL:
                continue
            budget[0] += len(raw)
            aux_list.append({
                "relative_path": "/".join(prefix + (name,)),
                "content_base64": base64.b64encode(raw).decode('ascii'),
            })

def discover_library():
    items = []
    total = [0]

    def add_file(agent, category, fmt, parts):
        try:
            text = read_text_file(parts, LIMIT)
        except (FileNotFoundError, PermissionError, UnicodeError, ValueError, OSError):
            return False
        size = len(text.encode('utf-8'))
        if total[0] + size > MAX_DISCOVER_TOTAL:
            return False
        total[0] += size
        items.append({
            "agent": agent,
            "category": category,
            "format": fmt,
            "label": parts[-1],
            "path": os.path.join(home, *parts),
            "relative_path": "/".join(parts),
            "content": text,
            "aux_files": [],
        })
        return True

    # Claude Code global files
    add_file("claude-code", "settings", "json", (".claude", "settings.json"))
    add_file("claude-code", "mcps", "json", (".claude.json",))
    add_file("claude-code", "mcps", "json", (".claude", ".claude.json"))
    add_file("claude-code", "rules", "markdown", (".claude", "CLAUDE.md"))

    # Codex global files
    add_file("codex", "settings", "toml", (".codex", "config.toml"))
    add_file("codex", "rules", "markdown", (".codex", "AGENTS.md"))

    # Antigravity global files
    if not add_file("antigravity", "settings", "json", (".gemini", "config", "config.json")):
        add_file("antigravity", "settings", "json", (".gemini", "settings.json"))
    add_file("antigravity", "mcps", "json", (".gemini", "config", "mcp_config.json"))
    add_file("antigravity", "rules", "markdown", (".gemini", "GEMINI.md"))

    # Antigravity global rules directory (.gemini/config/rules/*.md)
    try:
        rules_fd = open_dir_chain((".gemini", "config", "rules"))
    except OSError:
        rules_fd = None
    if rules_fd is not None:
        try:
            for name in sorted(os.listdir(rules_fd)):
                if not name.endswith(".md"):
                    continue
                add_file("antigravity", "rules", "markdown", (".gemini", "config", "rules", name))
        finally:
            os.close(rules_fd)

    # Skills directories for all 3 agents
    skill_roots = (
        ("claude-code", (".claude", "skills")),
        ("codex", (".codex", "skills")),
        ("antigravity", (".gemini", "config", "skills")),
        ("antigravity", (".gemini", "skills")),
    )
    for agent, root_parts in skill_roots:
        try:
            root_fd = open_dir_chain(root_parts)
        except OSError:
            continue
        try:
            for skill_name in sorted(os.listdir(root_fd)):
                try:
                    skill_fd = os.open(skill_name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=root_fd)
                except OSError:
                    continue
                try:
                    try:
                        text = read_bytes_at(skill_fd, "SKILL.md", LIMIT).decode("utf-8")
                    except (FileNotFoundError, PermissionError, UnicodeError, ValueError, OSError):
                        continue
                    size = len(text.encode("utf-8"))
                    if total[0] + size > MAX_DISCOVER_TOTAL:
                        continue
                    aux = []
                    aux_budget = [0]
                    collect_skill_aux(skill_fd, (), aux, aux_budget, reject_symlinks=False)
                    if total[0] + size + aux_budget[0] > MAX_DISCOVER_TOTAL:
                        aux = []
                    else:
                        total[0] += aux_budget[0]
                    total[0] += size
                    rel_parts = root_parts + (skill_name, "SKILL.md")
                    items.append({
                        "agent": agent,
                        "category": "skills",
                        "format": "markdown",
                        "label": "SKILL.md",
                        "path": os.path.join(home, *rel_parts),
                        "relative_path": "/".join(rel_parts),
                        "content": text,
                        "aux_files": aux,
                    })
                finally:
                    os.close(skill_fd)
        finally:
            os.close(root_fd)

    return {"items": items}

def read_library_skill(relative_path):
    if not isinstance(relative_path, str) or '\0' in relative_path or '\\' in relative_path:
        raise ValueError('unsupported')
    parts = tuple(p for p in relative_path.split('/') if p)
    if len(parts) < 3 or parts[-1] != 'SKILL.md' or relative_path.startswith('/'):
        raise ValueError('unsupported')
    root_parts = parts[:-2]
    skill_name = parts[-2]
    if root_parts not in ALLOWED_SKILL_ROOTS or skill_name in ('.', '..'):
        raise ValueError('unsupported')
    skill_fd = open_dir_chain(root_parts + (skill_name,))
    try:
        text = read_bytes_at(skill_fd, 'SKILL.md', LIMIT).decode('utf-8')
        aux = []
        collect_skill_aux(skill_fd, (), aux, [0], reject_symlinks=True)
        return {
            "path": os.path.join(home, *parts),
            "content": text,
            "aux_files": aux,
        }
    finally:
        os.close(skill_fd)

reply({"host":socket.gethostname(),"user":account.pw_name,"home":home})
for line in sys.stdin:
    try:
        if len(line) > 8 * LIMIT: raise ValueError('unsupported')
        request=json.loads(line)
        op=request['op']
        if op=='discover_library': reply(discover_library())
        elif op=='read_library_skill': reply(read_library_skill(request['relative_path']))
        else:
            parts=FILES[request['id']]
            if op=='read': reply(load(parts))
            elif op=='save': reply(save(parts,request['expected'],request['content']))
            else: raise ValueError('unsupported')
    except FileNotFoundError: reply({"error":"missing"})
    except PermissionError: reply({"error":"permission"})
    except UnicodeError: reply({"error":"encoding"})
    except OSError as e:
        if e.errno in (errno.ELOOP,errno.ENOTDIR): reply({"error":"disallowed"})
        else: reply({"error":"io"})
    except (ValueError,KeyError,TypeError): reply({"error":"unsupported"})
