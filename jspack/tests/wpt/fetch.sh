#!/bin/bash
# Скачивает срез web-platform-tests (WPT) на коммите из wpt_dirs.txt в tree/ (папка в .gitignore, в git не попадает).
# Не git clone: полный и sparse clone падали по времени. Дерево каталогов — через gh api (по каталогам: общее
# дерево WPT усекается GitHub), файлы — с raw.githubusercontent.com. Объём ограничен 300 МБ.
#   jspack/tests/wpt/fetch.sh           скачать недостающее (повторный запуск докачивает пропущенное)
#   jspack/tests/wpt/fetch.sh --check   только показать объём, ничего не скачивать
cd "$(dirname "$0")" || exit 2
export WPT_CHECK_ONLY=0; [ "$1" = "--check" ] && WPT_CHECK_ONLY=1
python3 -I - "$PWD" "$WPT_CHECK_ONLY" <<'PY'
import json, os, subprocess, sys, time, urllib.parse, urllib.request
from concurrent.futures import ThreadPoolExecutor

HERE, CHECK = sys.argv[1], sys.argv[2] == "1"
REPO = "web-platform-tests/wpt"
CAP = 300 * 1000 * 1000
sha, dirs = None, []
for line in open(os.path.join(HERE, "wpt_dirs.txt"), encoding="utf-8"):
    line = line.strip()
    if not line or line.startswith("#"):
        continue
    if line.startswith("sha "):
        sha = line[4:].strip()
    else:
        dirs.append(line.strip("/"))
if not sha or len(sha) != 40:
    sys.exit("в wpt_dirs.txt нет закреплённого коммита (строка «sha <40 символов>»)")

def gh_tree(tree_sha, recursive):
    q = f"repos/{REPO}/git/trees/{tree_sha}" + ("?recursive=1" if recursive else "")
    for attempt in range(4):  # GitHub иногда рвёт TLS: повтор
        try:
            return json.loads(subprocess.check_output(["gh", "api", q], stderr=subprocess.DEVNULL))
        except subprocess.CalledProcessError:
            if attempt == 3:
                raise
            time.sleep(3 * (attempt + 1))

def subtree_sha(path):
    # идём по пути сверху вниз, каждый шаг — обычный (не рекурсивный) запрос
    cur = sha
    for part in path.split("/"):
        t = gh_tree(cur, False)
        ent = [e for e in t["tree"] if e["path"] == part and e["type"] == "tree"]
        if not ent:
            sys.exit(f"в WPT нет каталога {path} на коммите {sha}")
        cur = ent[0]["sha"]
    return cur

files = {}
for d in dirs:
    t = gh_tree(subtree_sha(d), True)
    if t.get("truncated"):
        sys.exit(f"дерево каталога {d} усечено GitHub: сузить срез")
    for e in t["tree"]:
        if e["type"] == "blob":
            files[f"{d}/{e['path']}"] = e.get("size", 0)
total = sum(files.values())
print(f"коммит {sha}: каталогов {len(dirs)}, файлов {len(files)}, объём {total / 1e6:.1f} МБ")
if total > CAP:
    sys.exit(f"объём {total / 1e6:.1f} МБ больше лимита 300 МБ: сузить срез")
if CHECK:
    sys.exit(0)

root = os.path.join(HERE, "tree")
os.makedirs(root, exist_ok=True)
stamp = os.path.join(root, ".sha")
if os.path.exists(stamp) and open(stamp).read().strip() != sha:
    sys.exit(f"tree/ стоит на другом коммите ({open(stamp).read().strip()}); удалить tree/ и повторить")
todo = []
for p, size in files.items():
    dst = os.path.join(root, p)
    if os.path.exists(dst) and os.path.getsize(dst) == size:
        continue
    todo.append((p, size, dst))
print(f"к скачиванию: {len(todo)} файлов (остальные уже есть)")

def get(item):
    p, size, dst = item
    url = f"https://raw.githubusercontent.com/{REPO}/{sha}/" + urllib.parse.quote(p)
    for attempt in range(3):
        try:
            with urllib.request.urlopen(url, timeout=60) as r:
                data = r.read()
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "wb") as f:
                f.write(data)
            return p, len(data) == size
        except Exception as e:
            err = e
    return p, f"{err}"

bad = []
with ThreadPoolExecutor(8) as ex:
    for i, (p, ok) in enumerate(ex.map(get, todo), 1):
        if ok is not True:
            bad.append((p, ok))
        if i % 500 == 0:
            print(f"скачано {i}/{len(todo)}")
if bad:
    for p, why in bad[:20]:
        print("не скачан:", p, why if isinstance(why, str) else "размер не совпал", file=sys.stderr)
    sys.exit(f"не скачано файлов: {len(bad)}")
with open(stamp, "w") as f:
    f.write(sha + "\n")
print(f"готово: tree/ на коммите {sha}")
PY
