"""Pose ONNX Runtime (MIT, Microsoft) dans un dossier : `python3 -I onnxruntime.py <dossier>`.

Source : la roue `onnxruntime` publiée sur PyPI, version et empreinte figées ci-dessous (Linux x86_64). Bibliothèque
standard seulement. À exécuter à la construction du serveur, jamais à l'exécution.
"""

import hashlib
import io
import json
import pathlib
import sys
import urllib.request
import zipfile

VERSION = "1.32.0"
ROUE = "onnxruntime-1.32.0-cp312-cp312-manylinux_2_28_x86_64.whl"
EMPREINTE = "99e1074c4b2197accd5073052a465361be17b89c093b8ffb6e6bd8f986c52df8"

# La roue ne contient que les mentions des briques tierces ; la licence MIT demande que son texte suive la bibliothèque.
LICENCE = """MIT License

Copyright (c) Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


def main():
    cible = pathlib.Path(sys.argv[1])
    cible.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(f"https://pypi.org/pypi/onnxruntime/{VERSION}/json") as r:
        roue = next(u for u in json.load(r)["urls"] if u["filename"] == ROUE)
    with urllib.request.urlopen(roue["url"]) as r:
        octets = r.read()
    if hashlib.sha256(octets).hexdigest() != EMPREINTE:
        sys.exit("roue inattendue")
    with zipfile.ZipFile(io.BytesIO(octets)) as z:
        (cible / "libonnxruntime.so").write_bytes(z.read(f"onnxruntime/capi/libonnxruntime.so.{VERSION}"))
        (cible / "ONNXRUNTIME-MENTIONS-TIERCES.txt").write_bytes(z.read("onnxruntime/ThirdPartyNotices.txt"))
    (cible / "ONNXRUNTIME-LICENCE.txt").write_text(LICENCE, encoding="utf-8")
    print(f"ONNX Runtime {VERSION} posé dans {cible}")


if __name__ == "__main__":
    main()
