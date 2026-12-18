# Contrat mobile par module

Un module mobile neuf ajoute ici **son propre fichier** `<module>.txt` (une route par ligne, `MÉTHODE /chemin/{param}`, comme
`../routes.txt`) et, si besoin, `../cles_ignorees.d/<module>.txt`. Les bancs Kotlin et Swift lisent `routes.txt` **et** tous
les fichiers de ce dossier ; le test `contrat_routes_d` (Rust) vérifie le format et l'absence de doublon. Ne plus ajouter de
ligne à `routes.txt` ni à `cles_ignorees.txt` : c'est ce qui faisait entrer en conflit les PR mobiles parallèles.
Les fixtures du module vont dans un sous-dossier `contrat/mobile/<module>/` avec leur propre test de contrat (modèle : `individu/`).
