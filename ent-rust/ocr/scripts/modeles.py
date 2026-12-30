"""Pose les modèles PP-OCRv6 (Apache-2.0, PaddleOCR) dans un dossier : `python3 -I modeles.py <dossier>`.

Source : la roue `rapidocr` publiée sur PyPI, version et empreintes figées ci-dessous. Aucune dépendance hors bibliothèque
standard. À exécuter à la construction du serveur, jamais à l'exécution (le lecteur n'a pas de réseau).
"""

import hashlib
import io
import json
import pathlib
import sys
import urllib.request
import zipfile

VERSION = "3.10.1"
FICHIERS = {
    "det.onnx": "rapidocr/models/PP-OCRv6_det_small.onnx",
    "rec.onnx": "rapidocr/models/PP-OCRv6_rec_small.onnx",
}
EMPREINTES = {
    "det.onnx": "090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f",
    "rec.onnx": "6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884",
}


def champs(octets):
    """Champs d'un message protobuf : (numéro, valeur) ; seules les valeurs de longueur préfixée sont rendues."""
    i = 0

    def entier():
        nonlocal i
        v = d = 0
        while True:
            o = octets[i]
            i += 1
            v |= (o & 0x7F) << d
            d += 7
            if o < 0x80:
                return v

    while i < len(octets):
        cle = entier()
        numero, genre = cle >> 3, cle & 7
        if genre == 0:
            entier()
        elif genre == 1:
            i += 8
        elif genre == 5:
            i += 4
        elif genre == 2:
            n = entier()
            yield numero, octets[i : i + n]
            i += n
        else:
            raise ValueError("modèle ONNX illisible")


def dictionnaire(modele):
    """La liste des caractères reconnus est rangée dans les métadonnées du modèle (ModelProto, champ 14)."""
    for numero, valeur in champs(modele):
        if numero == 14:
            entree = dict(champs(valeur))
            if entree.get(1) == b"character":
                texte = entree[2].decode("utf-8")
                return texte if texte.endswith("\n") else texte + "\n"
    raise ValueError("liste de caractères absente du modèle")


def main():
    cible = pathlib.Path(sys.argv[1])
    cible.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(f"https://pypi.org/pypi/rapidocr/{VERSION}/json") as r:
        roue = next(u for u in json.load(r)["urls"] if u["filename"].endswith(".whl"))
    with urllib.request.urlopen(roue["url"]) as r:
        octets = r.read()
    if hashlib.sha256(octets).hexdigest() != roue["digests"]["sha256"]:
        sys.exit("roue corrompue")
    with zipfile.ZipFile(io.BytesIO(octets)) as z:
        for nom, chemin in FICHIERS.items():
            contenu = z.read(chemin)
            if hashlib.sha256(contenu).hexdigest() != EMPREINTES[nom]:
                sys.exit(f"{nom} : empreinte inattendue")
            (cible / nom).write_bytes(contenu)
        # Licences des modèles, distribuées avec eux (Apache-2.0).
        for nom in ("LICENSE", "MODEL_LICENSES.md"):
            (cible / nom).write_bytes(z.read(f"rapidocr-{VERSION}.dist-info/licenses/{nom}"))
    (cible / "dict.txt").write_text(dictionnaire((cible / "rec.onnx").read_bytes()), encoding="utf-8")
    print(f"modèles posés dans {cible}")


if __name__ == "__main__":
    main()
