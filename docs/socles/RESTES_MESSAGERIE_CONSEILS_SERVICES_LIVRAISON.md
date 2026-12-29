# Restes messagerie, conseils et services : livraison (28 décembre 2026)

Branche `claude/project-thread-u86lve`, empilée sur le paquet 17 (PR 779). Migrations 7920 à 7923.

## Livré
| Ligne | Contenu | Surfaces | Preuves |
|---|---|---|---|
| 16:M8 | Fils de classe et de délégués | serveur, web, Android, iOS | `crates/ent-db/src/msg_groupes.rs`, `tests_msg_groupes.rs` |
| 31:AU10 | Bilan des règles sur douze mois, retour « utile ou non », purge du journal après 400 jours | serveur, web | `regles_bilan.rs`, `tests_automatismes.rs` |
| 22:C4 | Bilan de fin de cycle : avis, arrêt, visa, immuabilité, réouverture en version suivante, prise de connaissance | serveur, web, famille sur les applications | `evaluations_bilan_cycle.rs`, `tests_evaluations.rs` |
| 30:CH6 | Une étape de plan porte sa carte ; le plan suit l'état réel de la carte. Écran « Messages à la suite » : liste, création de 2 à 5 étapes, préparation, carte, arrêt (qui annule la carte) | serveur, web, Android, iOS | `ia_plans.rs`, `modules/ia/plans.rs`, `AssistantPlans.kt`, `AssistantPlans.swift`, `tests_ia_commandes.rs` |
| 30:CH9 | Dictée sur l'appareil seulement dans l'assistant ; le bouton n'apparaît pas si l'appareil ne sait pas reconnaître hors ligne | Android (12 et plus), iOS | `BoutonDictee.kt`, `BoutonDictee.swift` |
| 10:T15 (EDT-232) | Heures dues, faites et placées sur l'année ; les semaines en entreprise ne comptent pas | serveur, web (page des cours) | `edt_heures.rs` |
| 22:C9 | Référentiel de diplôme (code du diplôme) et saisie collée de ses éléments | web | `modules/competences/` |

## Choix faits
- **16:M8** : tables propres `ent_msg_groupe*` au lieu d'étendre `ent_msg_fil`, contrairement à la conception M8b : les règles d'accès des fils familles ne sont pas touchées.
- **31:AU11** (affectation à une boîte) : pas de code. Le routage des demandes (règles, tri, prise, réaffectation) couvre le besoin ; l'affectation sur le texte libre reste exclue (NJ-87).
- **10:T13** (noms et séances dans les demandes) et **39:ST7** (stages et emploi du temps) : déjà livrés (paquets 13 et 17). Les dates de stage à simuler et les cours libérés par intervenant (EDT-233, EDT-234) viennent de ST7.

## Pas fait
- CH6 : les plans n'enchaînent que des envois de messages, seule commande du registre exécutable par l'assistant. Les écrans Android et iOS ne sont pas compilés ici (seul le cœur Android est testé).
- CH9 : appel dicté (aucune commande d'appel préparée par l'assistant).
- C9 : aide IA à la structure d'un référentiel ; aucun lien entre les critères de CCF (socle 38) et les éléments du référentiel.
- AU10 : pas d'écran mobile (réglage d'établissement, web).

## Non vérifié ici
- Écrans Compose Android (pas de SDK) et tout le Swift : seuls le cœur Android et le serveur ont été compilés et testés ; la CI compile les applications.

## Contre-relecture du 2026-12-28

Corrigé :
- **iPhone** : l'écran des fils de classe attendait des champs que le serveur n'envoie pas (il n'aurait rien affiché). Fixtures partagées `contrat/mobile/messagerie_classes/` et `bilans_cycle/`, comparées au serveur et décodées par le web, Android et l'iPhone.
- **Signalements** : un élève pouvait effacer la preuve en retirant son message ; les adultes gardent le texte d'un message signalé. Un adulte ne classe plus le signalement de son propre message. La direction et le CPE sont avisés quand l'auteur est un adulte ou qu'aucun adulte du fil n'a plus d'accès ; ils peuvent lire et modérer tout fil, et voient dans leur liste ceux où un signalement attend.
- **Avis au téléphone** : le toucher ouvre les fils de classe, plus la messagerie des familles.
- **Bilans de cycle** : un professeur de groupe voit la classe même s'il n'évalue pas le premier élève ; la relance n'écrit qu'aux familles qui peuvent lire le bilan ; rapprocher deux fiches d'un élève reste possible avec un bilan visé.
- **Règles** : la purge du journal passe sous le verrou du balayage.
- **CI** : jour de l'établissement au lieu de `CURRENT_DATE`, suppressions écrites en clair (garde des finances), registre des tables trié.
