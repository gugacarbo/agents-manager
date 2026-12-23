# Fixed operation used over a single authenticated SSH session. Inputs arrive only as JSON data.
import base64
import errno
import hashlib
import json
import os
import pwd
import re
import socket
import stat
import sys
import tempfile
import time

LIMIT = 1024 * 1024
MAX_SKILL_AUX_FILES = 64
MAX_SKILL_AUX_FILE_SIZE = 256 * 1024
MAX_SKILL_AUX_TOTAL = 1024 * 1024
MAX_DISCOVER_TOTAL = 4 * 1024 * 1024
def utf8_names(fd):
    # Names that are not valid UTF-8 cannot be reported as JSON (the app
    # rejects lone surrogates), so they are skipped instead of failing the
    # whole listing.
    names = []
    for name in os.listdir(fd):
        try:
            name.encode('utf-8')
        except UnicodeEncodeError:
            continue
        names.append(name)
    return names

STAGE_PREFIX = '.agents-manager-'
ALLOWED_AGENTS = ("claude-code", "codex", "antigravity")
ALLOWED_CATEGORIES = ("mcps", "settings", "rules", "skills")
SLUG_RE = re.compile(r"^[a-zA-Z0-9_-]+$")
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
def resolve_home(pw_dir):
    # The account home may itself be a symlink (e.g. /home/u -> /data/u): it
    # is resolved once here. Links below it are still refused by O_NOFOLLOW.
    return os.path.realpath(pw_dir)

account = pwd.getpwuid(os.getuid())
home = resolve_home(account.pw_dir)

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

ORPHAN_MAX_AGE_SECONDS = 3600

def sweep_orphans(dir_fd):
    # Remove stale `.agents-manager-*` temporaries left by a killed process or
    # disconnected host. Fresh ones are kept: another writer may own them.
    try:
        names = os.listdir(dir_fd)
    except OSError:
        return
    now = time.time()
    for name in names:
        if not name.startswith('.agents-manager-'): continue
        try:
            st = os.lstat(name, dir_fd=dir_fd)
            if stat.S_ISREG(st.st_mode) and now - st.st_mtime > ORPHAN_MAX_AGE_SECONDS:
                os.unlink(name, dir_fd=dir_fd)
        except OSError:
            pass

def _stat_fingerprint(st):
    return (st.st_dev, st.st_ino, st.st_mode, st.st_uid, st.st_gid, st.st_size, st.st_mtime_ns, st.st_ctime_ns)

def load(parts):
    parent = parent_for(parts)
    try:
        sweep_orphans(parent)
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=parent)
        try:
            # Non-atomic snapshot guard: capture metadata before reading and
            # confirm it is unchanged afterwards, so an in-place writer
            # cannot bind an old content hash to new xattrs (or vice versa).
            # Retry a few times; a perpetually changing file is unsupported.
            for _attempt in range(3):
                st_before = os.fstat(fd)
                if not stat.S_ISREG(st_before.st_mode) or st_before.st_size > LIMIT: raise ValueError('unsupported')
                attrs_before = xattrs(fd)
                os.lseek(fd, 0, os.SEEK_SET)
                data = bytearray()
                while len(data) <= LIMIT:
                    block = os.read(fd, min(65536, LIMIT + 1 - len(data)))
                    if not block: break
                    data.extend(block)
                if len(data) > LIMIT: raise ValueError('unsupported')
                st_after = os.fstat(fd)
                attrs_after = xattrs(fd)
                if _stat_fingerprint(st_before) == _stat_fingerprint(st_after) and attrs_before == attrs_after:
                    text = data.decode('utf-8')
                    return {"path": os.path.join(home,*parts), "content": text,
                            "sha256": hashlib.sha256(data).hexdigest(), "device": st_before.st_dev,
                            "inode": st_before.st_ino, "mode": st_before.st_mode, "uid": st_before.st_uid, "gid": st_before.st_gid,
                            "metadata_hash": metadata(st_before, attrs_before)}
            raise ValueError('unsupported')
        finally: os.close(fd)
    finally: os.close(parent)

def save(parts, expected, content):
    data = content.encode('utf-8')
    if len(data) > LIMIT: raise ValueError('unsupported')
    parent = parent_for(parts)
    tmpname = None
    try:
        sweep_orphans(parent)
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
                # The draft (possibly containing new secrets) is written while
                # the temporary is still 0o600; the target mode and xattrs are
                # applied only after the content is fsynced, right before the
                # rename revalidation, so an orphaned temp never carries the
                # target's (potentially wider) mode.
                remaining = data
                while remaining: remaining = remaining[os.write(new, remaining):]
                os.fsync(new)
                os.fchmod(new, stat.S_IMODE(st.st_mode))
                for name, value in attrs.items(): os.setxattr(new, name, value)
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

def collect_skill_aux(skill_fd, prefix, aux_list, budget, skipped, reject_symlinks=False):
    # Anything that cannot be transferred is recorded in `skipped`, so that no
    # caller can mistake a partial set for the whole tree.
    for name in sorted(os.listdir(skill_fd)):
        if prefix == () and name == 'SKILL.md':
            continue
        rel = "/".join(prefix + (name,))
        try:
            lstat = os.lstat(name, dir_fd=skill_fd)
        except OSError:
            skipped.append(rel)
            continue
        if stat.S_ISLNK(lstat.st_mode):
            if reject_symlinks:
                raise OSError(errno.ELOOP, 'symlink')
            skipped.append(rel)
            continue
        if stat.S_ISDIR(lstat.st_mode):
            try:
                child_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skill_fd)
            except OSError:
                if reject_symlinks:
                    raise
                skipped.append(rel)
                continue
            try:
                collect_skill_aux(child_fd, prefix + (name,), aux_list, budget, skipped, reject_symlinks)
            finally:
                os.close(child_fd)
        elif stat.S_ISREG(lstat.st_mode):
            if (len(aux_list) >= MAX_SKILL_AUX_FILES or lstat.st_size > MAX_SKILL_AUX_FILE_SIZE
                    or budget[0] + lstat.st_size > MAX_SKILL_AUX_TOTAL):
                skipped.append(rel)
                continue
            try:
                rel.encode('utf-8')
                raw = read_bytes_at(skill_fd, name, MAX_SKILL_AUX_FILE_SIZE)
            except (OSError, ValueError):
                skipped.append(rel)
                continue
            if budget[0] + len(raw) > MAX_SKILL_AUX_TOTAL:
                skipped.append(rel)
                continue
            budget[0] += len(raw)
            aux_list.append({
                "relative_path": rel,
                "content_base64": base64.b64encode(raw).decode('ascii'),
                "executable": bool(lstat.st_mode & 0o111),
            })
        else:
            skipped.append(rel)

def require_complete_tree(skill_fd):
    skipped = []
    collect_skill_aux(skill_fd, (), [], [0], skipped)
    if skipped:
        raise IncompleteError()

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

    # Global rules directories (<dir>/rules/*.md), same as the local adapters
    for agent, rules_parts in (
        ("claude-code", (".claude", "rules")),
        ("antigravity", (".gemini", "config", "rules")),
    ):
        try:
            rules_fd = open_dir_chain(rules_parts)
        except OSError:
            rules_fd = None
        if rules_fd is not None:
            try:
                for name in sorted(utf8_names(rules_fd)):
                    if name.endswith(".md"):
                        add_file(agent, "rules", "markdown", rules_parts + (name,))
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
            for skill_name in sorted(utf8_names(root_fd)):
                if skill_name.startswith(STAGE_PREFIX):
                    continue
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
                    skipped = []
                    collect_skill_aux(skill_fd, (), aux, aux_budget, skipped)
                    if total[0] + size + aux_budget[0] > MAX_DISCOVER_TOTAL:
                        aux = []
                        skipped.append('')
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
                        "incomplete": bool(skipped),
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
        skipped = []
        collect_skill_aux(skill_fd, (), aux, [0], skipped, reject_symlinks=True)
        if skipped:
            raise IncompleteError()
        return {
            "path": os.path.join(home, *parts),
            "content": text,
            "aux_files": aux,
        }
    finally:
        os.close(skill_fd)


class UnconfirmedError(Exception):
    pass


class IncompleteError(Exception):
    pass


def is_valid_slug(value):
    return isinstance(value, str) and bool(SLUG_RE.match(value))


def resolve_remote_root_parts(raw_path):
    if not isinstance(raw_path, str):
        raise ValueError('unsupported')
    if not raw_path or not raw_path.strip() or '\0' in raw_path or '\\' in raw_path:
        raise ValueError('unsupported')
    if raw_path == '~':
        return (home, ())
    if raw_path.startswith('~/'):
        base_dir = home
        rest = raw_path[2:]
    elif raw_path.startswith('~'):
        raise ValueError('unsupported')
    elif raw_path.startswith('/'):
        base_dir = '/'
        rest = raw_path[1:]
    else:
        base_dir = home
        rest = raw_path
    parts = []
    for segment in rest.split('/'):
        if segment == '':
            continue
        if segment in ('.', '..'):
            raise ValueError('unsupported')
        parts.append(segment)
    return (base_dir, tuple(parts))


def format_resolved_root(base_dir, parts):
    return base_dir if not parts else os.path.join(base_dir, *parts)


def open_dir_chain_at(start_fd, parts, create=False):
    fd = os.dup(start_fd)
    try:
        for component in parts:
            if (
                not isinstance(component, str)
                or component in ('', '.', '..')
                or '/' in component
                or '\\' in component
                or '\0' in component
            ):
                raise ValueError('unsupported')
            try:
                child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            except FileNotFoundError:
                if not create:
                    raise
                try:
                    os.mkdir(component, 0o755, dir_fd=fd)
                except FileExistsError:
                    pass
                child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise


def open_dir_chain_abs(base_dir, parts, create=False):
    fd = os.open(base_dir, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        return open_dir_chain_at(fd, parts, create=create)
    finally:
        os.close(fd)


def atomic_write_at(dir_fd, filename, data, limit=LIMIT):
    if (
        not isinstance(filename, str)
        or filename in ('', '.', '..')
        or '/' in filename
        or '\\' in filename
        or '\0' in filename
    ):
        raise ValueError('unsupported')
    if len(data) > limit:
        raise ValueError('unsupported')
    mode = 0o600
    try:
        st = os.lstat(filename, dir_fd=dir_fd)
        if stat.S_ISLNK(st.st_mode):
            raise OSError(errno.ELOOP, 'symlink')
        if not stat.S_ISREG(st.st_mode):
            raise ValueError('unsupported')
        mode = stat.S_IMODE(st.st_mode)
    except FileNotFoundError:
        pass
    sweep_orphans(dir_fd)
    tmpname = None
    try:
        for _ in range(32):
            candidate = '.agents-manager-' + os.urandom(16).hex()
            try:
                new_fd = os.open(
                    candidate,
                    os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                    0o600,
                    dir_fd=dir_fd,
                )
                tmpname = candidate
                break
            except FileExistsError:
                continue
        else:
            raise OSError('temporary file unavailable')
        try:
            # Stay 0o600 while writing; apply the target mode only after the
            # content is durable, immediately before the rename.
            remaining = data
            while remaining:
                written = os.write(new_fd, remaining)
                remaining = remaining[written:]
            os.fsync(new_fd)
            os.fchmod(new_fd, mode)
            os.fsync(new_fd)
        finally:
            os.close(new_fd)
        os.rename(tmpname, filename, src_dir_fd=dir_fd, dst_dir_fd=dir_fd)
        tmpname = None
        try:
            os.fsync(dir_fd)
        except OSError:
            raise UnconfirmedError()
        return hashlib.sha256(data).hexdigest()
    finally:
        if tmpname is not None:
            try:
                os.unlink(tmpname, dir_fd=dir_fd)
            except FileNotFoundError:
                pass


def fingerprint_dir(dir_fd, hasher):
    for name in sorted(os.listdir(dir_fd)):
        st = os.lstat(name, dir_fd=dir_fd)
        if stat.S_ISLNK(st.st_mode):
            raise OSError(errno.ELOOP, 'symlink')
        hasher.update(name.encode('utf-8'))
        if stat.S_ISDIR(st.st_mode):
            child_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=dir_fd)
            try:
                fingerprint_dir(child_fd, hasher)
            finally:
                os.close(child_fd)
        elif stat.S_ISREG(st.st_mode):
            hasher.update(read_bytes_at(dir_fd, name, LIMIT))
        else:
            raise ValueError('unsupported')


def validate_aux_files(aux_files):
    if aux_files is None:
        return []
    if not isinstance(aux_files, list) or len(aux_files) > MAX_SKILL_AUX_FILES:
        raise ValueError('unsupported')
    validated = []
    seen_paths = set()
    seen_dirs = set()
    total_bytes = 0
    for entry in aux_files:
        if not isinstance(entry, dict):
            raise ValueError('unsupported')
        rel = entry.get('relative_path')
        b64 = entry.get('content_base64')
        if not isinstance(rel, str) or not isinstance(b64, str):
            raise ValueError('unsupported')
        if not rel or rel.startswith('/') or '\0' in rel or '\\' in rel:
            raise ValueError('unsupported')
        parts = rel.split('/')
        if any(p in ('', '.', '..') for p in parts):
            raise ValueError('unsupported')
        parts_tuple = tuple(parts)
        if parts_tuple == ('SKILL.md',):
            raise ValueError('unsupported')
        if parts_tuple in seen_paths or parts_tuple in seen_dirs:
            raise ValueError('unsupported')
        for idx in range(1, len(parts_tuple)):
            prefix = parts_tuple[:idx]
            if prefix in seen_paths:
                raise ValueError('unsupported')
            seen_dirs.add(prefix)
        seen_paths.add(parts_tuple)
        try:
            raw = base64.b64decode(b64.encode('ascii'), validate=True)
        except Exception:
            raise ValueError('unsupported')
        if len(raw) > MAX_SKILL_AUX_FILE_SIZE:
            raise ValueError('unsupported')
        total_bytes += len(raw)
        if total_bytes > MAX_SKILL_AUX_TOTAL:
            raise ValueError('unsupported')
        validated.append((parts_tuple, raw, entry.get('executable') is True))
    return validated


def apply_executable(mode, executable):
    if not executable:
        return mode & ~0o111
    return mode | 0o100 | ((mode & 0o444) >> 2)


def existing_mode(dir_fd, parts):
    try:
        parent_fd = open_dir_chain_at(dir_fd, parts[:-1])
    except OSError:
        return 0o600
    try:
        st = os.lstat(parts[-1], dir_fd=parent_fd)
        return stat.S_IMODE(st.st_mode) if stat.S_ISREG(st.st_mode) else 0o600
    except OSError:
        return 0o600
    finally:
        os.close(parent_fd)


def write_new_file_at(dir_fd, name, data, mode):
    fd = os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=dir_fd)
    try:
        remaining = data
        while remaining:
            remaining = remaining[os.write(fd, remaining):]
        os.fchmod(fd, mode)
        os.fsync(fd)
    finally:
        os.close(fd)


def replace_skill_tree(skills_fd, name, content, validated_aux):
    """Builds the new tree beside the old one and swaps them by rename, so a
    failure at any point leaves the previous tree in place."""
    old_fd = None
    try:
        old_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skills_fd)
    except FileNotFoundError:
        pass
    token = os.urandom(16).hex()
    staged, trash = STAGE_PREFIX + 'stage-' + token, STAGE_PREFIX + 'old-' + token
    try:
        if old_fd is not None:
            require_complete_tree(old_fd)
        os.mkdir(staged, 0o755, dir_fd=skills_fd)
        stage_fd = None
        try:
            stage_fd = os.open(staged, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skills_fd)
            files = [(parts, raw, executable) for parts, raw, executable in validated_aux]
            files.append((('SKILL.md',), content, False))
            for parts, raw, executable in files:
                mode = 0o600 if old_fd is None else existing_mode(old_fd, parts)
                if parts != ('SKILL.md',):
                    mode = apply_executable(mode, executable)
                parent_fd = open_dir_chain_at(stage_fd, parts[:-1], create=True)
                try:
                    write_new_file_at(parent_fd, parts[-1], raw, mode)
                    os.fsync(parent_fd)
                finally:
                    os.close(parent_fd)
            os.fsync(stage_fd)
            if old_fd is not None:
                os.rename(name, trash, src_dir_fd=skills_fd, dst_dir_fd=skills_fd)
            try:
                os.rename(staged, name, src_dir_fd=skills_fd, dst_dir_fd=skills_fd)
            except OSError:
                if old_fd is not None:
                    os.rename(trash, name, src_dir_fd=skills_fd, dst_dir_fd=skills_fd)
                raise
        except BaseException:
            try:
                remove_dir_tree_at(skills_fd, staged)
            except OSError:
                pass
            raise
        finally:
            if stage_fd is not None:
                os.close(stage_fd)
    finally:
        if old_fd is not None:
            os.close(old_fd)
    try:
        if old_fd is not None:
            remove_dir_tree_at(skills_fd, trash)
        os.fsync(skills_fd)
    except OSError:
        raise UnconfirmedError()


def validate_library_rel_path(rel_path):
    if not isinstance(rel_path, str) or not rel_path or rel_path.startswith('/') or '\0' in rel_path or '\\' in rel_path:
        raise ValueError('unsupported')
    parts = rel_path.split('/')
    if any(p in ('', '.', '..') for p in parts):
        raise ValueError('unsupported')
    if len(parts) == 2:
        folder, filename = parts
        if folder == 'mcps' and filename.endswith('.json'):
            slug = filename[:-5]
            if is_valid_slug(slug):
                return ('mcps', None, slug, ('mcps', filename))
        elif folder == 'rules' and filename.endswith('.md'):
            slug = filename[:-3]
            if is_valid_slug(slug):
                return ('rules', None, slug, ('rules', filename))
        elif folder == 'settings' and filename.endswith('.json'):
            slug = filename[:-5]
            if is_valid_slug(slug):
                return ('settings', None, slug, ('settings', filename))
    elif len(parts) == 3:
        folder, sub, filename = parts
        if folder == 'settings' and sub in ALLOWED_AGENTS and (filename.endswith('.json') or filename.endswith('.toml')):
            slug = filename[:-5]
            if is_valid_slug(slug):
                return ('settings', sub, slug, ('settings', sub, filename))
        elif folder == 'skills' and filename == 'SKILL.md' and is_valid_slug(sub):
            return ('skills', None, sub, ('skills', sub, 'SKILL.md'))
    raise ValueError('unsupported')


def load_library_index(root_fd):
    try:
        st = os.lstat('index.json', dir_fd=root_fd)
        if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
            return []
        raw = read_bytes_at(root_fd, 'index.json', LIMIT)
        parsed = json.loads(raw.decode('utf-8'))
        if isinstance(parsed, list):
            return parsed
    except (FileNotFoundError, PermissionError, UnicodeError, ValueError, OSError):
        pass
    return []


def build_index_lookup(index_entries):
    by_rel_suffix = {}
    by_id = {}
    for entry in index_entries:
        if not isinstance(entry, dict):
            continue
        entry_id = entry.get('id')
        name = entry.get('name')
        source_path = entry.get('sourcePath')
        if not isinstance(entry_id, str) or not entry_id.strip():
            continue
        if not isinstance(name, str) or not name.strip():
            continue
        by_id[entry_id] = entry
        if isinstance(source_path, str) and source_path:
            norm = source_path.replace('\\', '/').rstrip('/')
            by_rel_suffix[norm] = entry
    return by_rel_suffix, by_id


def match_index_entry(by_rel_suffix, by_id, rel_path, default_id):
    suffix = '/' + rel_path
    for src, entry in by_rel_suffix.items():
        if src == rel_path or src.endswith(suffix):
            return entry.get('id', default_id), entry.get('name')
    if default_id in by_id:
        entry = by_id[default_id]
        return entry.get('id', default_id), entry.get('name')
    return default_id, None


def library_source_list(root_path):
    base_dir, root_parts = resolve_remote_root_parts(root_path)
    resolved_root = format_resolved_root(base_dir, root_parts)
    try:
        root_fd = open_dir_chain_abs(base_dir, root_parts, create=False)
    except FileNotFoundError:
        return {"root": resolved_root, "items": [], "index": []}

    try:
        index_entries = load_library_index(root_fd)
        by_rel_suffix, by_id = build_index_lookup(index_entries)
        items = []
        total = [0]

        def add_source_file(dir_fd, filename, category, agent, slug, rel_parts):
            try:
                st = os.lstat(filename, dir_fd=dir_fd)
                if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
                    return
                text = read_bytes_at(dir_fd, filename, LIMIT).decode('utf-8')
            except (FileNotFoundError, PermissionError, UnicodeError, ValueError, OSError):
                return
            size = len(text.encode('utf-8'))
            if total[0] + size > MAX_DISCOVER_TOTAL:
                return
            total[0] += size
            rel_path = "/".join(rel_parts)
            default_id = f"{category}--{agent}--{slug}" if agent else f"{category}--{slug}"
            id_hint, idx_name = match_index_entry(by_rel_suffix, by_id, rel_path, default_id)
            items.append({
                "id_hint": id_hint,
                "category": category,
                "agent": agent,
                "name": idx_name if idx_name else slug,
                "rel_path": rel_path,
                "path": os.path.join(resolved_root, *rel_parts),
                "content": text,
                "aux_files": [],
            })

        # 1. mcps/*.json
        try:
            mcps_fd = open_dir_chain_at(root_fd, ('mcps',), create=False)
        except OSError:
            mcps_fd = None
        if mcps_fd is not None:
            try:
                for fname in sorted(utf8_names(mcps_fd)):
                    if fname.endswith('.json') and is_valid_slug(fname[:-5]):
                        add_source_file(mcps_fd, fname, 'mcps', None, fname[:-5], ('mcps', fname))
            finally:
                os.close(mcps_fd)

        # 2. rules/*.md
        try:
            rules_fd = open_dir_chain_at(root_fd, ('rules',), create=False)
        except OSError:
            rules_fd = None
        if rules_fd is not None:
            try:
                for fname in sorted(utf8_names(rules_fd)):
                    if fname.endswith('.md') and is_valid_slug(fname[:-3]):
                        add_source_file(rules_fd, fname, 'rules', None, fname[:-3], ('rules', fname))
            finally:
                os.close(rules_fd)

        # 3. settings/*.json and settings/<agent>/*.json|toml
        try:
            settings_fd = open_dir_chain_at(root_fd, ('settings',), create=False)
        except OSError:
            settings_fd = None
        if settings_fd is not None:
            try:
                for fname in sorted(utf8_names(settings_fd)):
                    if fname.endswith('.json') and is_valid_slug(fname[:-5]):
                        add_source_file(settings_fd, fname, 'settings', None, fname[:-5], ('settings', fname))
                for agent in ALLOWED_AGENTS:
                    try:
                        agent_fd = open_dir_chain_at(settings_fd, (agent,), create=False)
                    except OSError:
                        continue
                    try:
                        for fname in sorted(utf8_names(agent_fd)):
                            if (fname.endswith('.json') or fname.endswith('.toml')) and is_valid_slug(fname[:-5]):
                                add_source_file(
                                    agent_fd,
                                    fname,
                                    'settings',
                                    agent,
                                    fname[:-5],
                                    ('settings', agent, fname),
                                )
                    finally:
                        os.close(agent_fd)
            finally:
                os.close(settings_fd)

        # 4. skills/*/SKILL.md
        try:
            skills_fd = open_dir_chain_at(root_fd, ('skills',), create=False)
        except OSError:
            skills_fd = None
        if skills_fd is not None:
            try:
                for skill_slug in sorted(utf8_names(skills_fd)):
                    if not is_valid_slug(skill_slug):
                        continue
                    try:
                        skill_fd = os.open(skill_slug, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skills_fd)
                    except OSError:
                        continue
                    try:
                        try:
                            st = os.lstat('SKILL.md', dir_fd=skill_fd)
                            if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
                                continue
                            text = read_bytes_at(skill_fd, 'SKILL.md', LIMIT).decode('utf-8')
                        except (FileNotFoundError, PermissionError, UnicodeError, ValueError, OSError):
                            continue
                        size = len(text.encode('utf-8'))
                        if total[0] + size > MAX_DISCOVER_TOTAL:
                            continue
                        aux = []
                        aux_budget = [0]
                        skipped = []
                        collect_skill_aux(skill_fd, (), aux, aux_budget, skipped)
                        if total[0] + size + aux_budget[0] > MAX_DISCOVER_TOTAL:
                            aux = []
                            skipped.append('')
                        else:
                            total[0] += aux_budget[0]
                        total[0] += size
                        rel_parts = ('skills', skill_slug, 'SKILL.md')
                        rel_path = "/".join(rel_parts)
                        default_id = f"skills--{skill_slug}"
                        id_hint, idx_name = match_index_entry(by_rel_suffix, by_id, rel_path, default_id)
                        items.append({
                            "id_hint": id_hint,
                            "category": "skills",
                            "agent": None,
                            "name": idx_name if idx_name else skill_slug,
                            "rel_path": rel_path,
                            "path": os.path.join(resolved_root, *rel_parts),
                            "content": text,
                            "aux_files": aux,
                            "incomplete": bool(skipped),
                        })
                    finally:
                        os.close(skill_fd)
            finally:
                os.close(skills_fd)

        return {"root": resolved_root, "items": items, "index": index_entries}
    finally:
        os.close(root_fd)


def payload_fingerprint(dir_fd, hasher):
    # Files only, matching the client's fingerprint of a transferred skill.
    for name in sorted(os.listdir(dir_fd)):
        st = os.lstat(name, dir_fd=dir_fd)
        if stat.S_ISDIR(st.st_mode):
            child_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=dir_fd)
            try:
                if any(files for _, _, files, _ in os.fwalk(dir_fd=child_fd)):
                    hasher.update(name.encode('utf-8'))
                    payload_fingerprint(child_fd, hasher)
            finally:
                os.close(child_fd)
        else:
            hasher.update(name.encode('utf-8'))
            hasher.update(read_bytes_at(dir_fd, name, LIMIT))


def current_digest(parent_fd, filename, whole_tree):
    """Digest of what a library write would replace, or None when nothing is there."""
    if whole_tree:
        if not os.listdir(parent_fd):
            return None
        require_complete_tree(parent_fd)
        digest = hashlib.sha256()
        payload_fingerprint(parent_fd, digest)
        return digest.hexdigest()
    try:
        return hashlib.sha256(read_bytes_at(parent_fd, filename, LIMIT)).hexdigest()
    except FileNotFoundError:
        return None


def index_matches(entry, entry_id, rel_path):
    if not isinstance(entry, dict):
        return False
    source = entry.get('sourcePath')
    if isinstance(source, str) and (source == rel_path or source.replace('\\', '/').endswith('/' + rel_path)):
        return True
    return entry.get('id') == entry_id


def read_index_for_update(root_fd):
    # An index that cannot be parsed is never overwritten.
    try:
        raw = read_bytes_at(root_fd, 'index.json', LIMIT)
    except FileNotFoundError:
        return []
    parsed = json.loads(raw.decode('utf-8'))
    if not isinstance(parsed, list):
        raise ValueError('unsupported')
    return parsed


def store_index(root_fd, entries):
    atomic_write_at(root_fd, 'index.json', json.dumps(entries, indent=2).encode('utf-8'))


def validate_index_entry(value):
    if value is None:
        return None
    if not isinstance(value, dict):
        raise ValueError('unsupported')
    entry = {key: value.get(key) for key in ('id', 'category', 'agent', 'name')}
    if (not all(isinstance(entry[key], str) and entry[key].strip() for key in ('id', 'category', 'name'))
            or entry['category'] not in ALLOWED_CATEGORIES
            or entry['agent'] not in (None,) + ALLOWED_AGENTS):
        raise ValueError('unsupported')
    return entry


def library_source_write(root_path, rel_path, content, aux_files=None, expected_sha256=None, index_entry=None):
    base_dir, root_parts = resolve_remote_root_parts(root_path)
    resolved_root = format_resolved_root(base_dir, root_parts)
    category, _, _, rel_parts = validate_library_rel_path(rel_path)
    if not isinstance(content, str):
        raise ValueError('unsupported')
    data = content.encode('utf-8')
    if len(data) > LIMIT:
        raise ValueError('unsupported')
    if category != 'skills':
        if aux_files:
            raise ValueError('unsupported')
        validated_aux = []
    else:
        validated_aux = validate_aux_files(aux_files)
    entry = validate_index_entry(index_entry)
    whole_tree = category == 'skills' and aux_files is not None
    parent_fd = open_dir_chain_abs(base_dir, root_parts + rel_parts[:-1], create=True)
    try:
        current = current_digest(parent_fd, rel_parts[-1], whole_tree)
        # A new main file must not adopt a directory that already holds others.
        occupied = (category == 'skills' and current is None and expected_sha256 is None
                    and os.listdir(parent_fd))
        if current != expected_sha256 or occupied:
            return {"error": "conflict"}
        root_fd = open_dir_chain_abs(base_dir, root_parts)
        try:
            index = None if entry is None else read_index_for_update(root_fd)
        finally:
            os.close(root_fd)
        if whole_tree:
            skills_fd = open_dir_chain_abs(base_dir, root_parts + rel_parts[:-2])
            try:
                replace_skill_tree(skills_fd, rel_parts[-2], data, validated_aux)
            finally:
                os.close(skills_fd)
            sha = hashlib.sha256(data).hexdigest()
        else:
            # Without an auxiliary set only SKILL.md changes; the rest stays.
            sha = atomic_write_at(parent_fd, rel_parts[-1], data)
        path = os.path.join(resolved_root, *rel_parts)
        if entry is not None:
            matches = [item for item in index if index_matches(item, entry['id'], rel_path)]
            if matches:
                for item in matches:
                    item['name'] = entry['name']
            else:
                index.append(dict(entry, sourcePath=path))
            root_fd = open_dir_chain_abs(base_dir, root_parts)
            try:
                store_index(root_fd, index)
            finally:
                os.close(root_fd)
        return {"path": path, "sha256": sha}
    finally:
        os.close(parent_fd)


def remove_dir_tree_at(parent_fd, name):
    st_dir = os.lstat(name, dir_fd=parent_fd)
    if stat.S_ISLNK(st_dir.st_mode):
        raise OSError(errno.ELOOP, 'symlink')
    if not stat.S_ISDIR(st_dir.st_mode):
        raise ValueError('unsupported')
    dir_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent_fd)
    try:
        for entry in os.listdir(dir_fd):
            st = os.lstat(entry, dir_fd=dir_fd)
            if stat.S_ISLNK(st.st_mode):
                raise OSError(errno.ELOOP, 'symlink')
            if stat.S_ISDIR(st.st_mode):
                remove_dir_tree_at(dir_fd, entry)
            else:
                os.unlink(entry, dir_fd=dir_fd)
    finally:
        os.close(dir_fd)
    os.rmdir(name, dir_fd=parent_fd)
    try:
        os.fsync(parent_fd)
    except OSError:
        raise UnconfirmedError()


def library_source_delete(root_path, rel_path, expected_sha256=None):
    base_dir, root_parts = resolve_remote_root_parts(root_path)
    category, _, slug, rel_parts = validate_library_rel_path(rel_path)
    try:
        root_fd = open_dir_chain_abs(base_dir, root_parts, create=False)
    except FileNotFoundError:
        return {"deleted": False}
    try:
        if expected_sha256 is not None:
            try:
                parent_fd = open_dir_chain_at(root_fd, rel_parts[:-1], create=False)
                try:
                    current = current_digest(parent_fd, rel_parts[-1], False)
                finally:
                    os.close(parent_fd)
            except FileNotFoundError:
                current = None
            if current != expected_sha256:
                return {"error": "conflict"}
        if category == 'skills':
            try:
                skills_fd = open_dir_chain_at(root_fd, ('skills',), create=False)
            except FileNotFoundError:
                return {"deleted": False}
            try:
                try:
                    skill_fd = os.open(slug, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=skills_fd)
                    try:
                        require_complete_tree(skill_fd)
                    finally:
                        os.close(skill_fd)
                    remove_dir_tree_at(skills_fd, slug)
                    return {"deleted": True}
                except FileNotFoundError:
                    return {"deleted": False}
            finally:
                os.close(skills_fd)
        else:
            try:
                parent_fd = open_dir_chain_at(root_fd, rel_parts[:-1], create=False)
            except FileNotFoundError:
                return {"deleted": False}
            try:
                try:
                    st = os.lstat(rel_parts[-1], dir_fd=parent_fd)
                except FileNotFoundError:
                    return {"deleted": False}
                if stat.S_ISLNK(st.st_mode):
                    raise OSError(errno.ELOOP, 'symlink')
                if not stat.S_ISREG(st.st_mode):
                    raise ValueError('unsupported')
                os.unlink(rel_parts[-1], dir_fd=parent_fd)
                try:
                    os.fsync(parent_fd)
                except OSError:
                    raise UnconfirmedError()
                return {"deleted": True}
            finally:
                os.close(parent_fd)
    finally:
        os.close(root_fd)


def safe_stat_under_home(parts):
    try:
        parent_fd = open_dir_chain_abs(home, parts[:-1], create=False)
    except FileNotFoundError:
        return False
    try:
        try:
            st = os.lstat(parts[-1], dir_fd=parent_fd)
        except FileNotFoundError:
            return False
        if stat.S_ISLNK(st.st_mode):
            raise OSError(errno.ELOOP, 'symlink')
        if not stat.S_ISREG(st.st_mode):
            raise ValueError('unsupported')
        return True
    finally:
        os.close(parent_fd)


def resolve_sync_target_parts(agent, category, slug=None):
    if agent not in ALLOWED_AGENTS or category not in ALLOWED_CATEGORIES:
        raise ValueError('unsupported')
    if category == 'skills':
        if not is_valid_slug(slug):
            raise ValueError('unsupported')
    elif slug is not None and slug != '':
        if not isinstance(slug, str) or '\0' in slug or '\\' in slug or '/' in slug or slug in ('.', '..'):
            raise ValueError('unsupported')
    if agent == 'claude-code':
        if category == 'mcps':
            return ('.claude.json',)
        if category == 'settings':
            return ('.claude', 'settings.json')
        if category == 'rules':
            return ('.claude', 'CLAUDE.md')
        return ('.claude', 'skills', slug, 'SKILL.md')
    if agent == 'codex':
        if category in ('mcps', 'settings'):
            return ('.codex', 'config.toml')
        if category == 'rules':
            return ('.codex', 'AGENTS.md')
        return ('.codex', 'skills', slug, 'SKILL.md')
    # antigravity
    if category == 'mcps':
        return ('.gemini', 'config', 'mcp_config.json')
    if category == 'settings':
        primary = ('.gemini', 'config', 'config.json')
        if safe_stat_under_home(primary):
            return primary
        fallback = ('.gemini', 'settings.json')
        if safe_stat_under_home(fallback):
            return fallback
        return primary
    if category == 'rules':
        return ('.gemini', 'GEMINI.md')
    return ('.gemini', 'config', 'skills', slug, 'SKILL.md')


def read_sync_target(agent, category, slug=None):
    parts = resolve_sync_target_parts(agent, category, slug)
    abs_path = os.path.join(home, *parts)
    try:
        parent_fd = open_dir_chain_abs(home, parts[:-1], create=False)
    except FileNotFoundError:
        return {
            "exists": False,
            "path": abs_path,
            "content": None,
            "sha256": None,
            "fingerprint": None,
            "aux_files": [],
        }
    try:
        try:
            st = os.lstat(parts[-1], dir_fd=parent_fd)
        except FileNotFoundError:
            # A skill directory holding other files is not an absent skill.
            if category == 'skills' and os.listdir(parent_fd):
                return {"error": "conflict"}
            return {
                "exists": False,
                "path": abs_path,
                "content": None,
                "sha256": None,
                "fingerprint": None,
                "aux_files": [],
            }
        if stat.S_ISLNK(st.st_mode):
            raise OSError(errno.ELOOP, 'symlink')
        if not stat.S_ISREG(st.st_mode):
            raise ValueError('unsupported')
        raw = read_bytes_at(parent_fd, parts[-1], LIMIT)
        text = raw.decode('utf-8')
        sha = hashlib.sha256(raw).hexdigest()
        if category == 'skills':
            aux = []
            skipped = []
            collect_skill_aux(parent_fd, (), aux, [0], skipped, reject_symlinks=True)
            if skipped:
                raise IncompleteError()
            digest = hashlib.sha256()
            fingerprint_dir(parent_fd, digest)
            fp = digest.hexdigest()
        else:
            aux = []
            fp = sha
        return {
            "exists": True,
            "path": abs_path,
            "content": text,
            "sha256": sha,
            "fingerprint": fp,
            "aux_files": aux,
        }
    finally:
        os.close(parent_fd)


def check_sync_target_conflict(parent_fd, filename, category, expected_sha256):
    try:
        st = os.lstat(filename, dir_fd=parent_fd)
    except FileNotFoundError:
        if category == 'skills' and os.listdir(parent_fd):
            return True
        return expected_sha256 is not None
    if stat.S_ISLNK(st.st_mode):
        raise OSError(errno.ELOOP, 'symlink')
    if not stat.S_ISREG(st.st_mode):
        raise ValueError('unsupported')
    if expected_sha256 is None:
        return True
    current_raw = read_bytes_at(parent_fd, filename, LIMIT)
    current_sha = hashlib.sha256(current_raw).hexdigest()
    if category == 'skills':
        digest = hashlib.sha256()
        fingerprint_dir(parent_fd, digest)
        current_fp = digest.hexdigest()
        return expected_sha256 not in (current_sha, current_fp)
    return expected_sha256 != current_sha


def write_sync_target(agent, category, slug, expected_sha256, content, aux_files=None):
    if not isinstance(content, str):
        raise ValueError('unsupported')
    data = content.encode('utf-8')
    if len(data) > LIMIT:
        raise ValueError('unsupported')
    if expected_sha256 is not None and (not isinstance(expected_sha256, str) or not expected_sha256):
        raise ValueError('unsupported')
    if category != 'skills':
        if aux_files:
            raise ValueError('unsupported')
        validated_aux = []
    else:
        validated_aux = validate_aux_files(aux_files)

    parts = resolve_sync_target_parts(agent, category, slug)
    abs_path = os.path.join(home, *parts)

    try:
        pre_fd = open_dir_chain_abs(home, parts[:-1], create=False)
    except FileNotFoundError:
        if expected_sha256 is not None:
            return {"error": "conflict"}
    else:
        try:
            if check_sync_target_conflict(pre_fd, parts[-1], category, expected_sha256):
                return {"error": "conflict"}
        finally:
            os.close(pre_fd)

    parent_fd = open_dir_chain_abs(home, parts[:-1], create=True)
    try:
        if check_sync_target_conflict(parent_fd, parts[-1], category, expected_sha256):
            return {"error": "conflict"}
        if category == 'skills':
            skills_fd = open_dir_chain_abs(home, parts[:-2])
            try:
                replace_skill_tree(skills_fd, parts[-2], data, validated_aux)
            finally:
                os.close(skills_fd)
            # The directory was swapped: reopen it before fingerprinting.
            os.close(parent_fd)
            parent_fd = None
            parent_fd = open_dir_chain_abs(home, parts[:-1])
            new_sha = hashlib.sha256(data).hexdigest()
            digest = hashlib.sha256()
            fingerprint_dir(parent_fd, digest)
            new_fp = digest.hexdigest()
        else:
            new_sha = atomic_write_at(parent_fd, parts[-1], data)
            new_fp = new_sha
        return {"path": abs_path, "sha256": new_sha, "fingerprint": new_fp}
    finally:
        if parent_fd is not None:
            os.close(parent_fd)


if __name__ == '__main__':
    reply({"host":socket.gethostname(),"user":account.pw_name,"home":home})
    # Requests are UTF-8 whatever the remote locale says, so read bytes.
    for raw_line in sys.stdin.buffer:
        try:
            line = raw_line.decode('utf-8')
            if len(line) > 8 * LIMIT: raise ValueError('unsupported')
            request=json.loads(line)
            op=request['op']
            if op=='discover_library': reply(discover_library())
            elif op=='read_library_skill': reply(read_library_skill(request['relative_path']))
            elif op=='library_source_list': reply(library_source_list(request['root_path']))
            elif op=='library_source_write': reply(library_source_write(request['root_path'],request['rel_path'],request['content'],request.get('aux_files'),request.get('expected_sha256'),request.get('index_entry')))
            elif op=='library_source_delete': reply(library_source_delete(request['root_path'],request['rel_path'],request.get('expected_sha256')))
            elif op=='read_sync_target': reply(read_sync_target(request['agent'],request['category'],request.get('slug')))
            elif op=='write_sync_target': reply(write_sync_target(request['agent'],request['category'],request.get('slug'),request.get('expected_sha256'),request['content'],request.get('aux_files')))
            else:
                parts=FILES[request['id']]
                if op=='read': reply(load(parts))
                elif op=='save': reply(save(parts,request['expected'],request['content']))
                else: raise ValueError('unsupported')
        except UnconfirmedError: reply({"error":"unconfirmed"})
        except IncompleteError: reply({"error":"incomplete"})
        except FileNotFoundError: reply({"error":"missing"})
        except PermissionError: reply({"error":"permission"})
        except UnicodeError: reply({"error":"encoding"})
        except OSError as e:
            if e.errno in (errno.ELOOP,errno.ENOTDIR): reply({"error":"disallowed"})
            else: reply({"error":"io"})
        except (ValueError,KeyError,TypeError): reply({"error":"unsupported"})
