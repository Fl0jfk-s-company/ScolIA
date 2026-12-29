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
    print(f"ONNX Runtime {VERSION} posé dans {cible}")


if __name__ == "__main__":
    main()
