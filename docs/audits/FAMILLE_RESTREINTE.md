# Responsable interdit ou sans autorité, réinscription, santé des sorties

Suite de l'audit de sécurité du 2026-12-22 (constats 02-01, 02-02, 02-03, 03-02, 04-01, 05-03, 11-02, 11-03, 12-02, 12-03, 13-01).
**Niveau : implémenté et testé en local. Le choix par défaut du §1 est proposé, à confirmer par Florian.**

## 1. Règle

| Situation du responsable | Lecture | Actes |
|---|---|---|
| Autorité parentale, aucune interdiction | selon les droits du lien | selon les droits du lien |
| Sans autorité parentale | ce que le lien ouvre (notes, vie scolaire) ; ni internat, ni voyages, ni convocations d'examen | ni réinscription, ni orientation, ni examens, ni voyages |
| Visé par une interdiction en cours, quel que soit son objet | **rien** : ni l'enfant, ni l'autre parent | aucun |
| Idem, réglage de l'établissement ouvert, avec autorité | notes et bulletins | aucun |
| Idem, interdiction de communication ou ordonnance de protection | rien, même si le réglage est ouvert | aucun |

Restent toujours ouverts : ses propres factures et mandats s'il est payeur (`docs/socles/04_DROITS_DES_PARENTS.md`, §4), et ses demandes sur ses données personnelles. Représentant légal d'un mineur, il reste partie à une procédure disciplinaire, sauf interdiction de communication ou ordonnance de protection. La messagerie et
les annonces sont fermées comme le reste depuis le 2026-12-23 (décision de Florian) ; la direction peut les rouvrir, comme toute autre rubrique.

L'interdiction s'applique du premier au dernier jour prévu, puis se rouvre seule. Une interdiction posée sur un simple nom
vaut pour les liens créés ensuite, quel qu'en soit l'objet, tant que la direction ne les a pas confirmés dans
`/web/messages/liens-a-verifier` (règle D25).

Deux réglages, réservés au droit `remise.interdire` (et `liens.juridique.gerer` pour le premier), avec motif obligatoire pour ouvrir et trace au journal :

- **un seul parent** : sur la fiche de l'élève, tableau des responsables, « Choisir ses accès » (une case par rubrique,
  `PUT /dossier/liens/{id}/rubriques`, migration 6455). Une nouvelle interdiction referme tout ; la levée rend le réglage
  d'avant. Règle complète : `docs/socles/04_DROITS_DES_PARENTS.md` ;
- **tous les parents visés** : `/web/parametres/responsables-interdits`.

Avis d'un juriste à recueillir avant la mise en service (D-342).

## 2. Où est la règle

- `ent_eleve_lien_famille` (migration 6437) : à utiliser pour **toute** lecture ou notification destinée à une famille.
- `ent_eleve_lien_famille_sollicitable` : la même, sans les personnes « ne pas solliciter » (rendez-vous, rencontres, avis).
- `ent_eleve_lien_scolarite` : notes et bulletins seulement.
- `ent_eleve_lien_defense` : représentant légal partie à une procédure disciplinaire ; nature de document
  `discipline.convocation` (signature et coffre).
- `ent_eleve_lien_rubrique` (6455) : un lien par rubrique ouverte ; c'est elle qui décide pour notes, vie scolaire, emploi du
  temps, cahier, messagerie, annonces, rendez-vous, documents et activités.
- `GET /famille/enfants?pour=messagerie` et `?pour=discipline` : la liste des enfants des écrans qui gardent leur règle.
  L'enfant fermé ailleurs n'y a que son nom, sans classe ni droit.
- Avis et relecture avant remise (`ntf/destinataires.rs`) : chaque droit suit sa rubrique.
- Santé et suivi psychologique (`ent_san_famille_autorisee`) : fermés aussi par une interdiction posée sur un simple nom,
  et dès sa pose, avant même son premier jour.
- `ent_eleve_lien_communicant` et `ent_eleve_lien_sollicitable` : le décompte des accords déjà donnés, pour qu'un refus antérieur du parent interdit ne disparaisse pas.
- `ent_eleve_lien_actif` : argent et écrans du personnel seulement.
- En Rust : `lien_parent_eleve` (lecture), `est_titulaire_autorise` (acte), `parent_lit_notes` (notes).

## 3. Réinscription

Chaque responsable retrouve ses coordonnées, jamais celles de l'autre (nom et qualité seulement). L'adresse n'est plus
recopiée dans le dossier : elle se lit sur la fiche, donc une adresse protégée ensuite le reste. Les copies sont effacées.

## 4. Santé des sorties

Le porteur ne lit la santé qu'après la validation de la direction, et seulement pour les élèves des classes validées. Un
élève ou une classe ajoutés ensuite attendent le bouton « Accepter ces élèves » de la fiche de sortie. Un élève sous
confidentialité renforcée est introuvable pour un porteur qui n'y a pas droit. Le cercle de soins voit tous les participants.

## 5. Limites

- Le récapitulatif santé n'a pas encore d'écran : l'attente se lit dans la liste des élèves de la sortie et par l'API.
- Les sorties déjà validées avant la migration sont réputées acceptées ; celles qui ne l'étaient pas attendent la direction.
- Le parent interdit reste compté parmi les titulaires d'un accord (image, voix). Il peut refuser, ou retirer l'accord
  qu'il a donné ; il ne peut plus en donner un. L'accord reste donc bloqué jusqu'à la levée : aucune saisie d'une réponse
  papier n'existe pour les accords ni les formulaires. Il retire depuis « Mes accords », jamais depuis un formulaire
  structuré.
- Les applis mobiles partent encore de `/famille/enfants` : un parent interdit de remise n'y ouvre pas de nouveau fil et
  n'y trouve pas sa procédure disciplinaire. Le web, si.
- Les annonces d'un enfant fermé ne se lisent que par l'API.
- « Autoriser les sorties » d'un responsable sans autorité parentale dépend toujours de la case de son lien.
