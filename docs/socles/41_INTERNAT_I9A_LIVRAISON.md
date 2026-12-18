# Socle 41 « Internat » — lot I9a « Nuits du mois » : livraison

Conception : `docs/socles/41_INTERNAT.md` §16, INT-233, R-IT35, D-034 (mode suivi), §24. Niveau : **implémenté, testé en local** ; ni validé, ni prêt pilote. Aucune PR ouverte ne couvrait I9 ; I9a ne dépend que d'I2 à I4 (versés) et ne lit rien du socle 24.

## Ce qui est fait
| Domaine | Livré |
|---|---|
| Migration | **2833** : `ent_internat_nuit_mois` (versions en ajout seul), `ent_internat_nuit_non_servie` (causes codées). RLS, `BEFORE TRUNCATE`, aucune fonction nouvelle. |
| Calcul (INT-233) | `POST /internat/nuits-mois/calculer` (`internat.gerer`) : pour chaque nuit passée du mois, l'**attendu de l'appel** (`ent_internat_attendu_calcule`, une seule source) donne par interne les nuits **dues** (rythme × calendrier), **servies** et **exceptionnelles**. Le mois en cours s'arrête à la veille ; un mois futur est refusé. |
| Versions | un recalcul qui ne change rien n'écrit rien ni n'émet d'événement ; une valeur modifiée ajoute la version suivante (l'historique transmis reste). Verrou de transaction par mois. |
| Causes (R-IT35) | regroupées : `fermeture`, `stage` (stage, mobilité), `sejour_scolaire`, `absence_famille` (absence annoncée, sortie), `decision_etablissement` (exclusion, santé), `autre`. **Jamais le motif** : ni « exclusion » ni « santé » ne sort. |
| Lecture | `GET /internat/nuits-mois?mois=` : `internat.gerer` ou `facturation.lire` ; version en vigueur par élève ; identifiants d'élèves, aucun nom, aucun montant. |
| Événement | `internat.nuits_mois` (mois, compteurs ; jamais de cause ni de nom). |

## Tests
3 tests purs et 3 tests sur base (`tests_internat_i9.rs`) : calcul sur le banc (31 nuits), idempotence, version 2 sur changement, nuit exceptionnelle, causes regroupées sans fuite de motif, mois en cours, mois futur, droits, gardes SQL. Garde de l'API : routes sans session → 401.

## Non fait, limites
- **Le 24 ne consomme pas encore ces quantités** (tarifs, remise d'ordre, prime : socles 24 et 26) ; aucun montant ici.
- État de comparaison avec Charlemagne et export (INT-234, R-IT36) : à faire (il lit le tarif du 24).
- Cautions (clé, badge, chambre) : à faire (dépôts du 24, états des lieux du 44).
- Une nuit retirée est classée par le **motif prioritaire** de l'attendu (fermeture, exclusion, santé, séjour, stage, mobilité, sortie) : une nuit à deux causes n'en porte qu'une.
- Pas de calcul planifié en fin de mois : à la demande.
- Une nuit exceptionnelle posée sur une nuit déjà due par le rythme reste due ; si elle est retirée, elle est non servie. Une nuit purement exceptionnelle retirée n'est ni due ni non servie.
- Des nuits qui disparaissent (séjour retiré, date de sortie) produisent une version à zéro ; `jusqu_a` fait partie de la comparaison (un mois devenu complet ajoute une version).
- Aucune garde sur un mois déjà consommé par le 24 : à décider avec le socle 24 (version consommée, mois clos).
- Élèves protégés : seuls des identifiants sortent ; le 24 masquera les noms à la jointure.
- Écrans : non.
