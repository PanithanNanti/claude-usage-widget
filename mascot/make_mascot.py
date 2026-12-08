#!/usr/bin/env python3
"""Make mascot/mascot.html from a plush-toy-3d web page: three.js from this folder instead of the CDN, no web fonts.
python3 mascot/make_mascot.py <toy page.html>   (the page from `toy.py web` in the plush-toy-3d skill)"""
import os, re, sys
src = sys.argv[1]
dst = os.path.join(os.path.dirname(os.path.abspath(__file__)), "mascot.html")
s = open(src, encoding="utf-8").read()
cdn = '{"imports":{"three":"https://cdn.jsdelivr.net/npm/three@0.170.0/build/three.module.js","three/addons/":"https://cdn.jsdelivr.net/npm/three@0.170.0/examples/jsm/"}}'
if s.count(cdn) != 1:
    sys.exit("the page's import map is not the expected three@0.170.0 one: update three/ and this script together")
s = s.replace(cdn, '{"imports":{"three":"./three/build/three.module.js","three/addons/":"./three/examples/jsm/"}}')
s = re.sub(r'<link rel="preconnect"[^>]*>\n', "", s)
s = re.sub(r'<link href="https://fonts.googleapis.com[^>]*>\n', "", s)
head = s.split("const GLB")[0]
if "https://" in head:
    sys.exit("the page still loads something from the internet: " + ", ".join(re.findall(r"https://\S+", head)))
open(dst, "w", encoding="utf-8").write(s)
print("wrote", dst, len(s), "bytes")
