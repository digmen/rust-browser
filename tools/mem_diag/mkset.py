# Страница только с выбранными внешними таблицами стилей (по порядку <link rel=stylesheet>).
# usage: python3 -I mkset.py <вход: страница с css-ссылками на file://> <выход.html> <индексы через запятую>
import re, sys
full = open(sys.argv[1], encoding='utf-8').read()
tags = [m.group(0) for m in re.finditer(r'<link\b[^>]*>', full, flags=re.I) if re.search(r'rel="?stylesheet', m.group(0), re.I)]
keep = set(int(x) for x in sys.argv[3].split(',') if x != '')
out = full
for i, t in enumerate(tags):
    if i not in keep:
        out = out.replace(t, '', 1)
open(sys.argv[2], 'w', encoding='utf-8').write(out)
print(sys.argv[2], len(keep), 'css')
