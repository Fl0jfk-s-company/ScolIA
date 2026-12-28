# Socle 14 « Accueil, sorties et sûreté » : conception compacte et plan des lots

**Statut :** conception minimale rédigée au démarrage du lot AC0 (aucune conception détaillée n'existait dans le dépôt ; la carte `docs/SOCLES.md` §14 donne le périmètre). À reprendre par une conception Opus complète avant AC2. **Plage de migrations :** 2280–2299 (règle 2000 + 20 × numéro du socle).

## 1. Besoins réels (déduits, à valider)

| Acteur | Ce qui lui fait perdre du temps, ce qu'il redoute |
|---|---|
| Accueil | Cahier papier des visiteurs illisible ; ne sait pas qui est encore dans les murs ; prévenir la personne visitée par téléphone ; badges non rendus. |
| Direction | En cas d'alerte (intrusion, incendie), ignorer combien d'adultes et d'élèves sont présents ; preuve des exercices PPMS pour la commission de sécurité. |
| Vie scolaire | Remise d'un élève à un adulte non autorisé ; sorties anticipées mal tracées ; élèves qui sortent sans droit. |
| Personnel | Être alerté sur son téléphone et savoir qui il doit avoir avec lui. |
| Familles | Savoir qui peut venir chercher l'enfant, être prévenues d'une sortie anticipée. |

## 2. Lots

| Lot | Contenu | État |
|---|---|---|
| **AC0** | Registre des visiteurs : arrivée, départ, badge, personne visitée, pièce vue (oui / non), accompagnants, visiteurs présents, relecture journalisée, anonymisation à 6 mois. | **Fait** (`14_ACCUEIL_SURETE_AC0_LIVRAISON.md`) |
| AC1 | Avis à la personne visitée à l'arrivée ; export CSV du registre. Reste : rendez-vous attendus (socle 19), pré-enregistrement. | **Fait** (PR 293) |
| AC2 | Remise d'un élève à une personne vérifiée contre le socle 4, refus tracés. Reste : sortie anticipée (assiduité, avis aux responsables) en AC3. | **Fait** (`14_ACCUEIL_SURETE_AC2_LIVRAISON.md`) |
| AC3 | Sortie anticipée (assiduité, avis aux responsables). Régimes et contrôle aux portes : existant sorties 062–065, badge 036 (écran en AC7). | **Fait** (`14_ACCUEIL_SURETE_AC3_LIVRAISON.md`) |
| AC4 | Mise en sûreté PPMS : alerte (réelle ou exercice), « qui est là » (appel du jour, internes via I5, visiteurs AC0), pointage en sécurité / manquant. Reste : appel d'urgence par adulte, personnels. | **Fait en partie** (`14_ACCUEIL_SURETE_AC4_LIVRAISON.md`) |
| AC5 | Comptes rendus d'exercice PPMS et registre de sécurité ; rappels des exercices (R-AC23 : un compte rendu par alerte levée, chiffres repris par le serveur, figé après validation direction ; R-AC24 : actions avec responsable et échéance, « faite » seule après validation ; R-AC25 : périodicité réglable, valeurs par défaut **proposées**, aucun envoi), migration 7831, écran `/web/surete/registre`. Pas de mobile. | **Codé, à vérifier** |
| AC6 | Main courante de l'accueil (serveur, web, mobile) : règles §3 bis, migration 7830. | **Codé, à vérifier** |
| AC7 | Écrans Leptos (accueil, présents, alerte), mobile. | à faire |
| AC8 | Appel d'un parent transformé en déclaration d'absence (existant 131 : `POST /vs/declarations/accueil`, écran web « Accueil : élève », module mobile « Appel d'un parent »). | **Fait** (à compiler et vérifier en CI) |

## 3. Règles du lot AC0

* **R-AC1** Un visiteur a un motif codé (`rendez_vous`, `parent`, `candidat_famille`, `livraison`, `prestataire`, `intervenant`, `inspection`, `officiel`, `autre`) et une personne (membre du personnel) ou un service visité.
* **R-AC2** La pièce d'identité est « vue » oui / non : ni numéro ni copie. Le badge visiteur est un numéro court libre.
* **R-AC3** Registre en ajout seul : le départ s'enregistre une fois (heure du serveur ou régularisation entre l'arrivée et maintenant) ; l'identité (nom, prénom, organisme) est effacée 6 mois après l'arrivée ; une visite ne se supprime jamais (déclencheur).
* **R-AC4** Une visite ouverte depuis plus de 18 h n'est plus comptée « sur site » : elle est listée « départ non enregistré ».
* **R-AC5** Enregistrer et voir les présents : `accueil.visiteurs` (administration, direction, secrétariat, vie scolaire, accueil). Relire le registre (noms d'adultes) : `accueil.registre` (administration, direction), 31 jours et 1000 lignes au plus, lecture journalisée. Les événements (`accueil.visite_arrivee`, `accueil.visite_depart`) ne portent ni nom ni organisme.
* **R-AC6** (AC4) Les visiteurs présents et leurs accompagnants comptent dans les adultes présents en cas d'alerte.

## 3 bis. Règles du lot AC6 (main courante)

* **R-AC17** Catégorie codée, heure du fait (24 h en arrière au plus par défaut, jamais dans le futur), texte court et factuel (500 caractères), personnes par leur rôle ; aucune donnée de santé ; événements sans texte.
* **R-AC18** Ajout seul : une correction est une nouvelle ligne (auteur ou suivi), les versions remplacées restent lisibles ; une transmission ne se retire pas.
* **R-AC19** Un fait transmis à la direction ou au CPE reste « à suivre » jusqu'à une suite écrite.
* **R-AC20** L'accueil lit le jour ; l'historique (31 jours) est réservé au suivi et journalisé.
* **R-AC21** Réglages : conservation (12 mois par défaut), saisie rétroactive, catégories masquées (jamais « autre »).
* **R-AC22** Au terme de la conservation, les textes sont effacés.

## 3 ter. Élève introuvable et sorties exceptionnelles (implémenté, à compiler et vérifier)

* **R-AC30** Une recherche s'ouvre depuis un appel, le portail ou autre (`accueil.alerte` ou `sorties.controler`) ; une seule ouverte par élève.
* **R-AC31** Dernières traces du jour (cours prévu, appel, infirmerie sans motif, portail, remise) et contacts (autorité parentale puis urgence, hors personnes visées par une interdiction).
* **R-AC32** Étapes horodatées en ajout seul, liste de contrôle ; **alertes simulées**, aucun envoi.
* **R-AC33** Clôture unique avec issue et compte rendu (migration 7840).
* **AS3** La famille demande une sortie exceptionnelle (web et mobile) et lit la réponse ; jour passé refusé.
* **DR-03** Le contrôle au portail prend le jour et l'heure de l'établissement ; ceux du client sont ignorés.

## 4. Choix par défaut (D-069)

6 mois de conservation de l'identité ; 18 h de visite ouverte ; accueil sans droit de relecture du registre.
