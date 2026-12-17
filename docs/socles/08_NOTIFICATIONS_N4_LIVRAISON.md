# Socle 8 — Notifications : livraison du lot N4 (gabarits et langues)

Statut : **implémenté ; tests purs verts en local (37 tests `ntf::`, 8 tests `ent-sms`)** ; scénarios contre PostgreSQL ajoutés (`tests_notifications_n4.rs`, feature `labo`) et exécutés par la CI ; **non validé** ; non prêt pilote, non prêt production. Conception : `08_NOTIFICATIONS.md` §9.7, §9.8, R-N25, R-N30, R-N62, lot N4. Aucune migration.

## Ce qui est livré
| Élément | Contenu |
|---|---|
| `ntf/gabarits.rs` | `Langue` (10 langues, `depuis_code` lit `pt-BR`, `zh-Hans`…), `Choix` (langue + FALC), `Valeurs` typées, `rendre()` : variante demandée, **repli sur le français** (jamais deux langues dans un message, R-N62), substitution en **une seule passe** (une valeur contenant `{jour}` n'est pas réinterprétée), erreur si variable inconnue ou accolade ouverte, valeurs codées **localisées** (date, demi-journée, sens d'une décision, « ce jour »), empreinte SHA-256 du texte rendu et version du gabarit pour le journal des envois (N8). |
| `ntf/traductions.rs` | 4 natures du parcours minimal (absence constatée, retard, absence justifiée, décision d'assiduité) × 9 langues (en, ar, es, pt, tr, ro, uk, ru, zh) ; variantes **FALC** (français) pour 3 natures (absence constatée, retard, absence justifiée). |
| `ntf/sms.rs` | `normaliser_gsm` (guillemets, apostrophe courbe, tirets, points de suspension, espaces fines et insécables ; translittération des lettres latines hors GSM-7 **dans le texte du gabarit seulement**, jamais dans un prénom), `analyser` (codage GSM-7 / UCS-2, unités, segments 160/153 et 70/67). Le jeu de caractères vient de `ent_sms::ovh::unites_gsm7` (nouveau, source unique avec `codage_pour`). |
| `ntf/assemblage.rs` | `verifier_traductions` : couverture du parcours minimal dans les 10 langues, FALC présent, mêmes variables que le français dans le corps, variables déclarées, lint de minimisation identique (titre et SMS ≤ C1, corps ≤ C2, C3 enveloppe seule), SMS qui nomme l'élève, doublons, nature absente. |
| `ntf/expedition.rs` | L'ancien `rendre` français est remplacé par `rendre_pour` : le titre et le corps remis dans l'ENT, transmis à l'ancien moteur (push, e-mail) et envoyés par e-mail aux personnes sans compte suivent `ent_personne_preference.langue` de **chaque destinataire** (rendu au dernier moment, R-N30). Langue absente, non livrée ou nature non traduite : français, comme avant. |

## Critères du lot (§19, N4)
- Rendu dans chaque langue présente : test sur les 4 natures × 10 langues (aucune variable résiduelle, prénom présent dans le titre et le SMS).
- Segments exacts : le SMS français de toutes les natures est en GSM-7 sur un segment ; les langues latines aussi (après translittération du gabarit) ; ar, uk, ru, zh en UCS-2 sur au plus deux segments (CN-72) ; accord avec `codage_pour` du fournisseur.
- Équivalence écran / notification : l'ENT et l'e-mail partent du même rendu ; le français est inchangé au caractère près (test).
- Scénarios base (CI) : une famille en `uk-UA` reçoit « Відсутність … » ; `de` retombe sur le français.

## Limites connues (à ne pas masquer)
1. **Traductions non relues par un locuteur** : écrites par ScolIA, à faire relire avant la production (conception : relecture humaine, jamais de traduction automatique à l'exécution).
2. **Le SMS rendu n'est pas encore celui qui part** : l'ancien moteur compose son SMS neutre lui-même. `Rendu.sms` et son décompte sont prêts pour le lot N5 (SMS OVH complet) ; N4 ne touche pas l'envoi.
3. **FALC** : le moteur et les textes existent, mais aucune préférence n'active encore le FALC (`ent_personne_preference.accessibilite` n'a pas cette valeur ; ajout au socle 4). L'expédition passe `falc = false`.
4. Les natures autres que le parcours minimal (santé, messagerie, autres avis d'assiduité) se rendent en **français** (repli) ; leurs traductions viennent avec le lot N11 de leur brique.
5. Pas encore tracés en base : langue servie, version du gabarit, empreinte (colonnes prévues au journal des envois du lot N8). `Rendu` les porte déjà.
6. Un prénom hors GSM-7 (« Çağla ») fait passer le SMS en UCS-2 : voulu (jamais de translittération d'un nom propre), le coût apparaît à l'aperçu des diffusions (N9).
7. Langues : liste de la conception (Q-N15) ; à ajuster aux familles des pilotes.
