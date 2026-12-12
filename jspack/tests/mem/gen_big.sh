#!/bin/bash
# Генерирует синтетический скрипт ~5 МБ из ~33 тысяч функций: gen_big.sh <выход.js> [call]
# без «call» функции только объявляются (память разбора и заглушек), с «call» — все вызываются по разу (ленивый перевод).
out="$1"; mode="${2:-decl}"
awk -v mode="$mode" -v q="'" 'BEGIN {
  for (i = 0; i < 33188; i++)
    printf "function fn%d(a,b){var x=a+b*%d;if(x>10){return x.toString()+%sabc%d%s;}var o={p:x,q:[1,2,3],r:function(z){return z+%d;}};return o.r(x)+o.p;}\n", i, i, q, i, q, i;
  if (mode == "call") printf "var t=0; for (var k=0;k<33188;k++) { t+=String(this[%sfn%s+k] ? this[%sfn%s+k](k,2) : 0).length; } console.log(t);\n", q, q, q, q;
  else print "var t=0; for (var k=0;k<10;k++) t+=fn33187(k,2).length; console.log(t);";
}' > "$out"
