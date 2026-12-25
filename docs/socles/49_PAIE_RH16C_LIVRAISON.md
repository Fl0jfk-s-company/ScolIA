# Socle 49 — RH-W4 et RH16c : bulletins à l'écran et consultation par la direction (livraison)

## Livré
- **RH-W4, « Mes bulletins de paie »** (`/web/rh/mes-bulletins`, tout le personnel) : liste des bulletins validés, détail du bulletin **du brut au net** puis chaque ligne **expliquée en langage simple** (RHP-276), téléchargement du PDF (route RH16b existante), et « Consultations de mes bulletins par la direction » (qui, quand, pourquoi). Aucune route nouvelle pour la lecture : `GET /rh/moi/bulletins`, `/rh/moi/bulletins/{id}`, `/pdf`.
- **RH16c, consultation individuelle par la direction** (RHP-193, R-RH35), droit existant `paie.bulletins.lire` (aucun par défaut) :
  - `GET /paie/salaries/{id}/bulletins` : bulletins validés d'un salarié, **sans aucun montant** ;
  - `POST /paie/bulletins/{id}/consultation` : détail d'un bulletin **sans impôt à la source, net avant impôt ni net à payer** (R-RH58), **motif obligatoire (10 à 500 caractères)**, journalisé en ajout seul avec le consultant et l'heure (migration **3076**, `ent_paie_bulletin_consultation`, RLS, déclencheurs d'ajout seul) ;
  - `GET /rh/moi/bulletins/consultations` : le salarié voit les consultations de ses bulletins.
  - Écran `/web/paie/bulletins` (entrée « Consulter un bulletin (paie) »).
- **Garde-fous** : jamais pour sa propre paie (« introuvable », sans indice, R-RH41) ; seuls les calculs `valide` ; **jamais en masse** : au plus 15 consultations par compte et par heure glissante ; le bulletin affiché disparaît dès que le salarié ou le bulletin change.

## Vérifié
- `cargo check` ent-types, ent-db (lib et tests `labo`), ent-api, ent-web-app ; `rustfmt` sur les fichiers touchés.
- Tests unitaires web : `paie_bulletins::modele` (mois, euros, taux, libellés, explications, parcours du net, motif) et navigation (entrée visible du personnel, absente des familles et élèves ; consultation selon le droit).
- Migration 3076 rejouée deux fois sur PostgreSQL 16 (schéma réduit) : CHECK du motif et déclencheur d'ajout seul vérifiés.
- Tests `ent-db` `tests_paie_rh16c` (5, feature `labo`) : **compilés mais non exécutés en local** (mémoire), la CI fait foi.

## Hors lot
- Archive remise au départ du salarié (RHP-195) et accès après départ (Q-RH9) ; dépôt « le jour du paiement » sans opposition (existe côté RH16b, pas d'écran d'opposition).
- Vérification en navigateur (axe-core, 375 px) : à passer à la première recette.
- Mobile : « Mes bulletins » existe déjà (RH16) ; la consultation par la direction reste au web (tâche exceptionnelle, jamais mobile).

**Lectures de masse (contre-revue du 22/12)** : les bulletins d’un calcul, la liste des calculs, le journal de paie et les comparaisons exigent `paie.calculer` ou `paie.valider`. Le droit `paie.bulletins.lire` seul n’ouvre que la consultation motivée.
