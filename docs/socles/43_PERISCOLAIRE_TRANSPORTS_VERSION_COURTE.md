> Version courte qui était dans ENT avant le 29/12/2026. La version longue `43_PERISCOLAIRE_TRANSPORTS.md` fait foi ; celle-ci est gardée pour ses notes de lots livrés.

# Socle 43 — Activités périscolaires et transports

**Date :** 2026-12-05 — **Statut :** conception rédigée par le fil 15 (Sonnet), **non décidée**, à relire par la contre-revue ; le premier lot (P0 et T0) est codé en local sur la même branche. Aucun accès à une base de production, à un secret ni à un environnement réel. Le code Next.js n'a pas été relu pour cette conception : ce qu'il fait est **[NV]** et reste à inventorier avant la reprise.
**À lire avec :** `CLAUDE.md` ; `docs/SOCLES.md` §43 ; `docs/SOCLE2_DOMAINES.md` D22 (PER-01 à PER-05, repris ici et renumérotés) ; conceptions `05_STRUCTURE.md` (sites, groupes, fermetures), `06_PERSONNELS.md` (agents, planning de service P15 : animateurs et surveillants), `12` (appel : composant à réutiliser), `18` (formulaires : inscription et autorisation), `24` (facturation : ligne à facturer), `34_SANTE.md` (PAI, allergies pour les ateliers), `40_RESTAURATION.md` (présence au repas), `41_INTERNAT.md` (sorties du soir), `42_SORTIES_VOYAGES.md` (sorties exceptionnelles).

**Conventions.** **[F]** fait vérifié dans le code. **[H]** hypothèse de terrain. **[NV]** non vérifié. **[R]** recommandation, non décidée. Numérotation propre : actions **PSC-100**…, règles **R-PS1**…, cas **CPS-01**…, questions **Q-PS1**…. **Plage de migrations : 6451–6459** (numéros hauts pour éviter les collisions entre fils ; à renuméroter au versement si besoin).

---

## 0. En bref

1. **Deux métiers, un socle.** (a) Les **activités** : clubs, association sportive, études surveillées, garderie, ateliers, accompagnement ; l'établissement propose, les familles choisissent, un adulte répond des élèves. (b) Les **transports scolaires** : lignes, arrêts, abonnés ; le plus souvent organisés par la région ou le département, donc **importés plus que saisis**.
2. **La vraie question d'une garderie ou d'une étude est la même que celle de l'internat : « qui est là, maintenant, sous la responsabilité de qui ? »** Une activité sans appel est une garderie sans surveillant. L'appel est celui du socle 12 ; tant que son composant n'est pas livré, le socle 43 tient une présence minimale, **jetable à la bascule** (R-PS6).
3. **Places, liste d'attente, autorisation.** Une activité a des places ; au-delà, la liste d'attente avance toute seule quand une place se libère ; un mineur ne s'inscrit qu'avec l'autorisation d'un responsable légal.
4. **Argent : le socle 43 ne facture pas.** Il pose des **lignes à facturer** que le socle 24 consomme (R-PS5). Aucun montant n'est calculé ici : un tarif informatif est porté par l'activité.
5. **Transport : lecture avant écriture.** Importer l'abonnement officiel (aperçu, refus codés, jamais d'écrasement silencieux), savoir **qui monte où** un jour donné, prévenir quand une ligne est annulée (région, grève, neige).

## 1. Thèse

Une activité est un **engagement daté d'un adulte et d'un lieu envers un groupe d'élèves**, avec des **séances** (ce qui a eu lieu), une **liste** (qui devait être là) et une **présence** (qui y était). Un abonnement de transport est un **droit daté d'un élève sur une ligne**, entre deux arrêts, certains jours. Rien n'est recopié d'un autre socle : l'élève, l'agent, le site et l'année sont lus, jamais dupliqués.

## 2. Existant

- **Rust [F]** : groupes et ateliers avec responsables datés (S2-2, `ent_groupe`, `ent_groupe_responsable`) ; restauration (`ent_repas_*`, socle 40) ; internat (socle 41). Aucune table d'activité ni de transport.
- **Next.js [NV]** : à inventorier en lecture seule avant la reprise (clubs, inscriptions aux activités, transports) ; ne rien en copier sans relecture.
- **Conséquence** : tout est à créer, sans migration de reprise dans ce premier lot (aucune table à projeter).

## 3. Acteurs et besoins

| Acteur | Ce qui lui fait perdre du temps | Ce qui le rassurerait |
|---|---|---|
| CPE, direction | tableurs d'inscriptions, parents qui rappellent pour savoir s'il reste une place | places et liste d'attente à jour ; qui est absent à l'étude de 17 h |
| Animateur, professeur, surveillant | feuille d'appel papier, absences non remontées | liste du jour sur le téléphone, appel en 20 secondes |
| Secrétariat, comptabilité | recopier les inscriptions pour facturer | lignes à facturer prêtes, par période |
| Familles | ne pas savoir ce qui existe, doubles autorisations | une page de choix, une autorisation, une confirmation |
| Élève | oublier l'heure ou la salle | rappel de la séance du jour |
| Accueil | « mon fils est-il resté à l'étude ? » | savoir qui est présent à l'étude sans déranger l'animateur |
| Gestionnaire (transport) | ressaisir l'export de la région | import avec aperçu, anomalies listées |

## 4. Règles [R]

- **R-PS1** Une activité appartient à une année et à un site ; elle a des jours, des heures, un responsable (agent) et un nombre de places (illimité possible). Elle est `brouillon`, `ouverte` (inscriptions), `close` (plus d'inscription, séances en cours) ou `annulee`.
- **R-PS2** Inscrire : un seul état par (activité, élève) tant qu'il est en cours ; place disponible ⇒ `inscrit`, sinon `attente` avec rang ; **jamais de surbooking**. Le retrait d'un inscrit fait **monter le premier de la liste** dans la même transaction (journalisé).
- **R-PS3** Autorisation : un élève mineur n'est `inscrit` que si l'inscription porte la date d'**autorisation d'un responsable légal** (donnée posée par la famille via le socle 18, ou par le secrétariat sur pièce). Sans elle l'inscription reste en `attente_autorisation` ; **pas de place consommée**.
- **R-PS4** Séance : une par jour d'activité ; `prevue`, `tenue`, `annulee` (motif codé : `absence_animateur`, `fermeture`, `meteo`, `effectif`, `autre`). Une séance annulée prévient les inscrits (socle 8) et propose l'étude de remplacement (D22/EDT).
- **R-PS5** Facturation : l'inscription confirmée dans une activité à **tarif** crée une **ligne à facturer** (période, montant informatif, élève) lue par le socle 24 ; le retrait avant consommation l'annule. Le socle 43 n'émet ni facture ni avoir.
- **R-PS6** Présence : un statut par (séance, élève) : `present`, `absent`, `excuse`, saisi par le responsable ou un droit de gestion ; **premier appel clôt la séance en `tenue`** ; une correction est tracée. Ce modèle est **provisoire** : à la livraison du composant d'appel du socle 12, la présence y est portée et cette table devient une projection puis disparaît.
- **R-PS7** Un élève inscrit à une activité qui chevauche son emploi du temps est **signalé**, pas refusé (CPS-02).
- **R-PS8** Santé : une activité peut exiger une aptitude (sport) ; la lecture des PAI et allergies reste au socle 34, jamais copiée ici.
- **R-PS9** Transport : un abonnement lie un élève à une ligne, un arrêt de montée, un arrêt de descente, des jours et une période ; **un seul abonnement actif par élève et par ligne** sur une période donnée ; la source est `saisie` ou `import`.
- **R-PS10** Import : aperçu obligatoire ; chaque ligne est **acceptée** ou **refusée avec un motif codé** (`eleve_inconnu`, `ligne_inconnue`, `arret_inconnu`, `chevauchement`, `dates`) ; une ligne refusée n'empêche pas les autres ; un abonnement `import` n'écrase jamais un abonnement `saisie`.
- **R-PS11** Minimisation : le nom d'un élève n'est jamais rendu dans un événement ; les listes d'arrêt sont lues par les droits de gestion, les listes de séance par le responsable et les droits de gestion.

## 5. Cas limites

- **CPS-01** Élève inscrit à deux activités sur le même créneau : permis (R-PS7), signalé au responsable.
- **CPS-02** Élève absent de l'établissement ce jour-là (absence socle 12) : présent attendu ⇒ `absent` automatique à terme ; à ce lot, simple signalement manuel.
- **CPS-03** Animateur absent : l'activité est annulée ou une suppléance est posée (socle 15) ; la séance garde son responsable d'origine et un remplaçant (lot suivant).
- **CPS-04** Élève majeur : l'autorisation est la sienne.
- **CPS-05** Garde alternée ou interdiction de remise : la remise en fin de garderie suit les règles du socle 4 (lot suivant).
- **CPS-06** Ligne de transport annulée la veille : avis aux abonnés (socle 8), lecture « qui monte à tel arrêt demain ».
- **CPS-07** Abonnement qui commence après la rentrée : permis ; ne couvre pas rétroactivement.
- **CPS-08** Élève qui change d'établissement : ses inscriptions et abonnements sont clos à la date de sortie (événement du socle 2, lot suivant).

## 6. Actions (PSC)

| ID | Action | Acteur | Règles clés | Droit |
|---|---|---|---|---|
| PSC-100 | Créer, ouvrir, clore, annuler une activité | CPE, direction | R-PS1 | `periscolaire.gerer` |
| PSC-101 | Inscrire, retirer, déplacer sur liste d'attente | CPE, direction ; famille (lot suivant) | R-PS2, R-PS3 | `periscolaire.gerer` |
| PSC-102 | Générer les séances d'une période | CPE, direction | jours fermés lus au socle 5 | `periscolaire.gerer` |
| PSC-103 | Faire l'appel d'une séance | responsable de l'activité, CPE | R-PS6 | responsable ou `periscolaire.gerer` |
| PSC-104 | Annuler une séance | responsable, CPE | R-PS4 | idem |
| PSC-105 | Voir les activités, places restantes, listes | tout le personnel concerné | R-PS11 | `periscolaire.lire` |
| PSC-200 | Créer lignes et arrêts de transport | gestionnaire | — | `transport.gerer` |
| PSC-201 | Abonner un élève, clore un abonnement | gestionnaire, secrétariat | R-PS9 | `transport.gerer` |
| PSC-202 | Importer des abonnements (aperçu puis application) | gestionnaire | R-PS10 | `transport.gerer` |
| PSC-203 | Qui monte à tel arrêt tel jour | accueil, vie scolaire, gestionnaire | R-PS11 | `transport.lire` |

## 7. Droits [R]

`periscolaire.gerer` (Admin, Direction, CPE ; inclut `periscolaire.lire`), `periscolaire.lire` (+ Administratif, Accueil), `transport.gerer` (Admin, Direction, Administratif ; inclut `transport.lire`), `transport.lire` (+ CPE, Accueil). Portée établissement ; la portée « mes activités » du responsable est portée par la désignation de l'activité, pas par une action. Aucune IA n'écrit ici sans confirmation humaine.

## 8. Événements

Charge : identifiants, jamais de nom. `activite.inscription` (confirmée, en attente, retirée, promue), `activite.seance_annulee`, `activite.appel_cloture`, `transport.abonnement_cree`, `transport.abonnement_clos`, `transport.import_applique`. Agrégat : l'élève pour les inscriptions et abonnements.

## 9. Modèle de données (sans JSON, D-036)

`ent_per_activite`, `ent_per_inscription`, `ent_per_seance`, `ent_per_presence`, `ent_per_a_facturer` (lot P0, migration 6451) ; `ent_transport_ligne`, `ent_transport_arret`, `ent_transport_abonnement` (lot T0, même migration). Clés composées `(etablissement_id, id)` partout, RLS posée à la création, suppression interdite sur les faits (inscriptions, séances, présences, abonnements : clôture seulement).

## 10. Lots

| Lot | Contenu | Dépend de |
|---|---|---|
| **P0** | activités, places, liste d'attente, autorisation, séances, présence provisoire, lignes à facturer | 5, 6 |
| **T0** | lignes, arrêts, abonnements, import avec aperçu, « qui monte » | 2 |
| P1 | inscription par la famille (formulaire 18), avis de séance annulée (8), calendrier de l'élève | 18, 8 |
| P2 | appel du socle 12 (fin de la présence provisoire), remise en fin de garderie, suppléance | 12, 4, 15 |
| P3 | facturation réelle (24), certificats de présence | 24 |
| T1 | avis de ligne annulée, grèves et intempéries, lecture mobile pour le car | 8, 11 |
| E1 | écrans Leptos, mobile | — |

## 11. Questions

- **Q-PS1** Les clubs sont-ils ouverts aux élèves d'autres établissements (association sportive d'un ensemble scolaire) ? **[R]** non dans le lot P0.
- **Q-PS2** Qui peut inscrire un élève sans autorisation familiale (activité obligatoire, étude imposée) ? **[R]** seule la direction, avec motif codé.
- **Q-PS3** Les lignes à facturer sont-elles mensuelles ou par séance ? **[R]** par période (mois) ; à confirmer avec le 24.
- **Q-PS4** Le périmètre des transports inclut-il les cars de sortie (socle 42) ? **[R]** non, ils restent au 42.
- **Q-PS5** Les abonnements importés doivent-ils être rapprochés par INE ou par identité ? **[R]** par INE puis identité, lot suivant ; ce premier lot importe par identifiant d'élève.

## 12. Faits, hypothèses, contradictions

**Faits [F]** : sites, groupes, responsables de groupes, salles existent ; D22 de `SOCLE2_DOMAINES.md` cite `ent_activite`, `ent_activite_inscription`, `ent_activite_seance`, `ent_transport_ligne`, `ent_transport_abonnement` **comme noms prévus** : cette conception les remplace par le préfixe `ent_per_` pour les activités (le préfixe `ent_activite_` risquerait de heurter le socle 19 agenda) et garde `ent_transport_` pour les transports. **Hypothèses [H]** : la région fournit un export (CSV) des abonnés ; les clubs se déroulent après les cours ; les tarifs sont mensuels. **Contradiction signalée** : `SOCLES.md` §43 dépend du socle 12 pour l'appel, qui n'est pas encore livré (R-PS6 le contourne, provisoirement).

## 13. État des lots (2026-12-05)

| Lot | État | Détail |
|---|---|---|
| P0 | **implémenté, testé en local** | migration 6451, module `ent-db/periscolaire.rs`, routes `/periscolaire/*`, 4 actions `periscolaire.*` / `transport.*`, 6 tests d'intégration (inscription, autorisation, liste d'attente et promotion, séances, appel, annulation, cloisonnement) |
| T0 | **implémenté, testé en local** | lignes, arrêts, abonnements (chevauchement refusé, clôture sans suppression), import avec aperçu et refus codés, « qui monte » ; routes `/transports/*` |
| E1 web | **implémenté, testé natif** | `ent-web-api/periscolaire.rs`, module Leptos `modules/periscolaire` (activités : création, état, inscriptions, retrait, autorisation, séances, appel ; transports : lignes, abonnements, « qui monte », import avec aperçu), logique d'écran testée (7 tests), droits `peut_*` et navigation. Écrans non vus dans un navigateur : audit lecteur d'écran à faire. |
| E1 mobile | **implémenté, cœur testé** | Android : cœur Kotlin `Periscolaire.kt` (7 tests verts) et écrans Compose (modules « Activités » et « Transports ») ; iOS : cœur Swift, tests et écrans SwiftUI (miroirs). Les écrans Compose et SwiftUI ne sont pas compilés dans le conteneur, comme les autres. Aucun test sur appareil. |
| P1 à P3, T1 | **implémentés (base, API, web, mobile) ; remise et PDF ajoutés (migration 6453)** | Inscription, retrait et calendrier par la famille (la demande vaut autorisation) ; avis de séance annulée et de place attribuée ; appel d'assiduité par le socle 12 (étude et accompagnement) ; facturation par le socle 24 (réservation `consomme_le`, repli en cas d'échec) ; attestation de présence (chiffres, PDF par le socle 7) ; avis de ligne (annulée, retard, grève, intempéries, déviation) avec notification des familles. Remise en fin de garderie : liste des personnes habilitées aujourd'hui (réutilise le contrôle d'interdiction du socle 4 posé par l'internat) et enregistrement figé ; attestation en PDF (`GET /periscolaire/eleves/{id}/attestation.pdf`, chiffres seulement). Écran de remise (web, Android, iOS). Suppléance (migration 6454) : `POST /periscolaire/seances/{id}/suppleant` ; le suppléant fait l'appel et la remise de cette séance seulement ; le responsable d'origine est conservé. Test de facturation de bout en bout (il a corrigé le code `payeur_manquant`). Écran de choix du suppléant (web) ; perturbations du jour (`GET /transports/perturbations` : avis du jour et élèves touchés, bandeau sur la page Transports). **Non fait :** lecture mobile des perturbations, intégration du formulaire 18 (décision à prendre : les objets de formulaire sont une liste fermée du socle 18 ; en attendant, la demande de la famille vaut autorisation), actions automatiques sur les séances en cas de grève (non voulues sans décision). |

Les listes du serveur rendent aussi `eleve_libelle` (« Prénom Nom ») pour l'appel et « qui monte » sur mobile.

Validé : tests du lot, RLS, registre des données et RGPD (traitement `periscolaire_transports`), séparation (72), ent-auth, clippy `-D warnings`. Non validé : CI complète, revue croisée.

**Études et garderie (2026-12-26, migration 7300) : écrit, non compilé.** Grille hebdomadaire par inscription, exception d'un soir (reste, ne reste pas ; l'accueil ne peut que signaler un départ), liste proposée à l'appel calculée par le serveur (`/periscolaire/seances/{id}/attendus`, utilisée par le web, Android et iOS), tableau « hors cours ce soir » (`/web/periscolaire/ce-soir`) et bouton d'appel d'assiduité sur les séances d'étude et d'accompagnement. Non fait : exception saisie par la famille, facturation d'un soir occasionnel, rapprochement avec les absences du jour, accès mobile au tableau.

### Lot L23, partie A (2026-12-26) : codé, non compilé

| Point | Contenu |
|---|---|
| PS0 | Responsables de groupe : plus de `DELETE` ; période vide (`au = du - 1`, migration 7290). |
| PS1 | Organisateurs, critères d'accès (niveau, classe, groupe, régime, âge), payeur (famille, établissement, organisateur), accord des titulaires par le moteur d'accords du socle 18 (migration 7291). |
| PS7 | Mode « priorités puis tirage » réglable par établissement et par activité ; aperçu, confirmation avec la même graine, trace figée et rejeu. |
| PS8 | Reconduction avec aperçu puis confirmation ; nouvelle activité en brouillon ; inscrits repris en `attente_autorisation`. |

Choix à valider : les règles ne remettent pas en cause les inscriptions déjà placées ; aucune autorisation n'est reportée d'une année sur l'autre ; priorités disponibles limitées à « déjà inscrit » et « sans autre activité ». Pas d'écran mobile (actes de gestion). Les critères de classe et de groupe existent côté serveur, pas encore à l'écran.

## 14. PS5, PS9, PS10 (lot L23, partie D) — codé, non compilé ni testé

- **PS5** (migration 7310) : transport adapté (logistique seulement, aucun motif médical) ; fichier des abonnés par autorité organisatrice (journalisé) ; alerte « dernier car » comparant le dernier départ à la fin des cours (séances EDT) et des activités, marge de 5 minutes, familles prévenues sur confirmation, une fois par élève et par jour.
- **PS9** (migration 7311) : la vitrine publique existait (partenariats). Ajoutés : convention avec alertes d'échéance et d'assurance ; code de suivi du partenaire (90 jours au plus, empreinte seule en base), qui exige une convention signée en cours et ne montre que des nombres.
  - Choix à montrer au DPO (27 décembre 2026) : les petits effectifs ne sont pas masqués, le partenaire peut lire « 1 inscrit ». Il reçoit ces élèves et aucun trait n'accompagne le chiffre. Le code de suivi est la seule identification : la route est publique, débit limité, réponse 404 uniforme. À ajouter aux essais : code expiré et code révoqué.
- **PS10** (migration 7312) : covoiturage (consentement, réciprocité, quartier ou commune sans chiffre ni voie, noms après accord, comptes sous interdiction et parents du même enfant écartés) ; fil d'information des services ; indicateurs.
- **Non fait** : écrans mobiles (les familles reçoivent les notifications) ; l'entrée « Covoiturage » est un lien depuis « Activités », pas une entrée de menu.

## 15. PS4, association sportive (lot L23, partie C) : codé, non compilé ni testé

- **Modèle** (migration 7305, tables `ent_as_*`) : cotisation par saison (la saison change au 1er août), adhésion, équipes, créneaux, membres, rencontres (entraînement, rencontre, compétition ; cadre UNSS ; niveau), convocations (rôle, réponse, présence, résultat individuel).
- **Autorisation** : un mineur n'est adhérent validé qu'avec l'accord d'**un** titulaire de l'autorité parentale (famille en ligne, ou secrétariat sur pièce) ; sa propre demande reste en attente ; l'élève majeur décide seul.
- **Cotisation** : une donnée copiée sur l'adhésion. Aucun encaissement, aucune facture : le module finances reste seul (liaison à décider).
- **Aptitude** : lue à la volée dans les inaptitudes d'EPS (socle 34), jamais recopiée ; montrée au seul encadrement, sans motif (`apte`, `adaptee`, `non_apte`). Inaptitude totale : pas de convocation comme participant, possible comme jeune officiel.
- **Droits** : aucune action nouvelle. `periscolaire.gerer` gère tout ; `periscolaire.lire` lit ; le professeur désigné encadrant d'une équipe compose, convoque et saisit pour elle. Pour qu'un coordonnateur EPS crée les équipes, lui donner `periscolaire.gerer` par un rôle paramétrable (D-017).
- **Écrans** : web `/web/association-sportive` (personnel) et `/web/mon-as` (famille, élève) ; mobile : convocations et réponse.
- **À valider** : un seul titulaire suffit ; pas d'export UNSS (licences) ni de certificat médical, volontairement.

### Autorisation de l'association sportive (réglage, 27 décembre 2026)

- **Décidé par le coordinateur** : réglage d'établissement, un seul titulaire de l'autorité parentale par défaut, ou les deux (migration 7306). Un titulaire dont l'autorité parentale ou le droit de communication est suspendu n'est ni attendu ni accepté. L'élève majeur décide seul.
- Une autorisation papier saisie par le secrétariat vaut accord complet : il ne l'enregistre qu'une fois les signatures exigées reçues.
- **Question ouverte pour le juriste** : un seul titulaire suffit-il pour l'adhésion à l'association sportive (acte usuel) ?
