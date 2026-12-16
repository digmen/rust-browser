# Делает варианты страницы для замеров (данные только во временной папке, в git не попадают).
# usage: python3 -I mkvariants.py <снимок.html> <папка-вывода>
# v1_html_css: без скриптов и картинок; v2_js_noimg: с скриптами, без картинок; v3_full: как есть.
import re, sys
src = open(sys.argv[1], encoding='utf-8', errors='replace').read()
out = sys.argv[2]
def strip(s, pat): return re.sub(pat, '', s, flags=re.S | re.I)
v1 = strip(src, r'<script\b[^>]*>.*?</script>')
v1 = re.sub(r'<script\b[^>]*/>', '', v1, flags=re.I)
v1 = strip(v1, r'<img\b[^>]*>')
v1 = strip(v1, r'<noscript\b[^>]*>.*?</noscript>')
open(out + '/v1_html_css.html', 'w', encoding='utf-8').write(v1)
open(out + '/v2_js_noimg.html', 'w', encoding='utf-8').write(strip(src, r'<img\b[^>]*>'))
open(out + '/v0_blank.html', 'w').write('<!DOCTYPE html><html><head><title>x</title></head><body></body></html>')
open(out + '/v3_full.html', 'w', encoding='utf-8').write(src)
