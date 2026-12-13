# Masques des boîtes à téléphones — mode d’emploi

Page : **Services → Masques téléphones** (`/masques`), réservée au personnel.

## 1. Préparer la liste

Un fichier Excel (`.xlsx`) ou CSV avec les colonnes **Classe**, **Nom**, **Prénom**, un élève par ligne, dans un seul onglet.
Si une classe s’appelle « 3E1 » ou « 5E2 », mettez la colonne Classe au format **Texte** dans Excel.

La liste reste sur l’ordinateur : elle n’est ni envoyée au serveur ni enregistrée. Après usage, rangez ou supprimez le fichier et le PDF : ils contiennent des noms d’élèves.

## 2. Générer le PDF

1. Déposez le fichier sur la page.
2. Lisez les alertes : classe de plus de 48 élèves, lignes incomplètes, doublons, noms sur deux lignes ou modifiés.
3. Cliquez sur **Télécharger le PDF** : 2 pages A4 par classe.

Un bac a 48 encoches. Au-delà, les derniers élèves par ordre alphabétique ne figurent sur aucun masque : pour un second bac, donnez-leur un autre nom de classe (« 3A bis »).

## 3. Imprimer et vérifier

- Carton ou papier épais, A4 portrait, recto seul, **taille réelle (100 %)** : jamais « Ajuster à la page ».
- **Faites d’abord un essai sur une seule classe** : le trait en bas de page doit mesurer **10 cm**, la zone en pointillés **18 × 26 cm**. Posez l’essai sur un bac avant d’imprimer le reste.

## 4. Découper et poser

1. Découpez le contour en pointillés. La classe et le côté restent écrits en haut de chaque feuille.
2. Évidez au cutter les rectangles **en pointillés** (ceux qui ont un nom).
3. Laissez fermés les rectangles gris sans nom.
4. Posez les feuilles côte à côte : **gauche (1/2)** à gauche, **droite (2/2)** à droite.

Les noms sont classés par ordre alphabétique, colonne par colonne, de haut en bas. Chaque nom est écrit au-dessus de son encoche.

## Limite

Les accents français s’impriment. Certaines lettres d’autres langues (`Ł`, `ć`, `ş`…) sortent sans leur signe ; la page signale les noms concernés.

## Pour la maintenance

Cotes : `app/lib/masques/geometrie.ts`. Lecture du fichier : `liste.ts`. PDF (Helvetica, aucune police ajoutée) : `pdf.ts`. Tests : `masques.test.ts`.
