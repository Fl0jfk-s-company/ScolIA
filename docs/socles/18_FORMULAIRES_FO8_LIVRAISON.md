# Socle 18, lot FO8 : renouvellement de rentrée (fiche de livraison)

Faits (2026-12-13). Conception : `18_FORMULAIRES.md` §10, §29 (FO8), FRM-209, FRM-268, CK-36, CK-40, CK-76, S18-10.

## Livré

| Couche | Contenu |
|---|---|
| Base | migration `2371_acc_campagne_renouvellement` : `ent_acc_campagne` (une par établissement et par année, close une fois, jamais modifiée), RLS, registre des données |
| Serveur (`accords_fo8.rs`) | plan de renouvellement de la famille, reprise explicite, ouverture et clôture de campagne, suivi chiffré, revue du catalogue |
| Validité | une décision **d'août** vaut pour l'année qui commence (jusqu'au 31 août suivant) ; le 31 août reste la fin des décisions de septembre à juillet (CK-36) |
| Routes | `GET /accords/renouvellement`, `POST /accords/renouvellement/reprendre`, `GET`/`POST /accords/campagne`, `POST /accords/campagne/cloturer`, `GET /accords/revue` (dans `accords_s18.rs`) |
| Web | `/web/frm/renouvellement` (famille : textes de l'an dernier et en vigueur, case « j'ai lu », reprise), `/web/frm/campagne` (revue, ouverture, suivi, clôture) |
| Mobile | Android et iOS : section « À reprendre pour la rentrée » et écran de reprise dans Autorisations |

## Règles tenues

- **Un geste, mais explicite** : la reprise exige la **version lue** (`version_vue`) ; si le texte a changé depuis, elle est refusée.
- **Nouveaux usages décochés** : seul un usage *accordé et expiré* par ce décideur se reprend. Un usage jamais décidé et un refus ne se reprennent pas (le serveur refuse, l'écran ne les envoie pas).
- **Aucune décision à la place de la famille** : la reprise est une décision du décideur lui-même (qualité calculée), journalisée `decision` avec le détail `renouvellement`, avec une date neuve. Le second titulaire ne voit rien à reprendre et ne peut rien reprendre pour l'autre.
- **Suivi sans identité** : la campagne ne donne que des comptes par accord ; la lecture est journalisée (`lecture_detaillee`, détail `campagne_suivi`). Droit : `autorisations.gerer`.
- **Revue du catalogue** : texte provisoire, texte ancien (plus de 300 jours), brouillon en attente, aucune version publiée.

## Hors lot (explicite)

- **Envoi des relances** (FRM-209) : relève du socle 8 (notifications). Le suivi dit combien restent à renouveler, il n'écrit à personne.
- **Traductions** des textes (ligne FO8 « traductions ») : `ent_acc_traduction` n'est pas branchée à ce lot.
- Accords à validité **événement** (sorties, voyages) : jamais proposés au renouvellement de rentrée.
- Un objet qui exige une preuve **S2** n'est pas repris en un geste (le port de signature est absent : le serveur refuse plutôt que de simuler).

## Vérifications faites

Tests de base de données (`tests_accords_fo8`, normal et RLS stricte), régression accords FO1 et formulaires FO2, tests unitaires (validité d'août, statuts, raisons de revue), séparation entre établissements, tests web et clippy. Les applis Android et iOS n'ont pas pu être compilées dans l'environnement de rédaction (hôtes Google et Swift indisponibles) : leur CI fait foi.

## Suite du 2026-12-26 : relances (FRM-209)

Migration `7205_acc_relance` (un envoi au plus par campagne et par jour), `POST /accords/campagne/relancer` (droit `autorisations.gerer`, avis neutre aux comptes qui ont encore un choix expiré et peuvent le décider), bouton avec confirmation sur `/web/frm/campagne`. Reste : traductions des textes, écran mobile (rien de nouveau : l'avis arrive par les notifications).

## Suite du 2026-12-27 : traductions et écrans de signature (à compiler et tester)

- Traductions : migration `7209_acc_traduction` (par version publiée, français jamais remplacé, aucune traduction automatique), saisie sur `/web/autorisations/reglages` (`autorisations.parametrer`), lecture famille web, Android et iOS avec le français toujours affiché.
- Signature (FO3) : migration `7208_acc_signature_demande`, nature `accords.autorisation`, routes `POST /accords/signature/preparer` et `/conclure`. Seuls les accords à preuve **S2** passent par un document signé ; les accords S1 se répondent comme avant.
- Limites : comme tout document, rien ne s'émet en production sans le vrai cachet ; objets à sujet « personne » non couverts ; renouvellement de rentrée non traduit et toujours refusé en S2 ; aucun essai de base écrit pour ces deux parcours.
