# Socle 41 « Internat » — lot I7a « Bilan de la semaine » : livraison

Conception : `docs/socles/41_INTERNAT.md` §14.1, §14.3, §14.4, §19.10 (INT-202, INT-203, INT-204, INT-207), R-IT6, R-IT9, S-4114, §24. Niveau : **implémenté, testé en local** ; ni validé, ni prêt pilote. Frontend non touché.

Choix du lot : I7 (familles et élèves) n'avait ni code ni PR ; I7a est sa partie serveur la plus indépendante (le bilan relu et publié, qui porte aussi la règle R-IT9 de visibilité des faits). Le reste d'I7 (planning de la semaine, récapitulatif des sorties, annonces mobiles, avis de l'élève, IA) reste à faire.

## Ce qui est fait
| Domaine | Livré |
|---|---|
| Migration | **2831** : `ent_internat_bilan`, `ent_internat_bilan_ligne` (RLS, gardes d'immuabilité, jamais de suppression, un fait de liaison dans un seul bilan). |
| Brouillon (INT-203) | calculé par le serveur pour un élève (`POST /internat/bilans`) ou pour tous les internes logés (`POST /internat/bilans/semaine`) : nuits à l'internat sur nuits relevées, retards au retour, absences annoncées, sorties autorisées de la semaine suivante. Comptes et dates seulement : **aucun texte libre**, **jamais le motif d'une absence**, **la nuit à l'infirmerie n'est comptée nulle part** (R-IT6). Idempotent : régénérer remplace les lignes calculées et garde les faits choisis. |
| Relecture (INT-204) | ajout d'un fait de liaison de la semaine (non masqué, du même élève, publié dans un seul bilan), texte relu de 1 à 500 caractères ; correction ou retrait d'une ligne. |
| Publication | geste explicite d'une personne (`internat.gerer`), semaine commencée, au moins une ligne ; le bilan et ses lignes sont ensuite figés (service et base). Événement `internat.bilan_hebdomadaire` (semaine, nombre de lignes ; jamais de texte). |
| Lecture famille (INT-202, INT-207) | `GET /internat/bilans/famille?eleve_id=` : titulaire au sens commun (`titulaire_pour_tx`) ou élève lui-même ; brouillons invisibles ; aucun identifiant de fait de liaison ; les parents d'un majeur qui a choisi `majeur_info_parents = jamais` ne voient pas le bilan. |
| API | 9 chemins `/internat/bilans*` (`ent-api/src/internat_bilan.rs`), session obligatoire. |

## Tests
2 tests purs et 4 tests sur base (`tests_internat_i7.rs`) : brouillon calculé et idempotent, relecture et publication, gel (service et gardes SQL), famille et élève, autre famille refusée, majeur, droits, dates. Garde de l'API : toutes les routes sans session → 401 (`tests_internat.rs`).

## Non fait, limites
- Pas d'action `internat.bilan.publier` distincte : `internat.gerer` (comme I8), pour ne pas changer `Action::TOUTES`.
- Génération et publication à la demande, à partir du jeudi de la semaine (S-4114) ; aucune veille planifiée, `jour_bilan` non lu.
- Parents d'un majeur : lecture et avis seulement si `majeur_info_parents = toujours` (`si_a_charge` refusé, comme `famille_lecture_tx`).
- Péremption : à la publication, une ligne calculée non corrigée dont la source a changé bloque (régénérer) ; une donnée apparue après la génération n'est pas détectée. Un fait masqué après son ajout est retiré à la publication.
- Portée du personnel et élèves protégés : `personnel_exiger` sur chaque geste ; les listes filtrent.
- Droit : `internat.gerer` au lieu de `internat.bilan.publier` / `internat.rediger_bilan` (écart à la conception, pour ne pas changer `Action::TOUTES`).
- Brouillon rédigé par l'IA (INT-203 côté IA, INT-249) : lot I13. Récapitulatif hebdomadaire des sorties (INT-201), planning (INT-200), avis d'absence aux familles (INT-205, INT-206), inscription de l'élève aux activités (INT-208) : tranches suivantes d'I7.
- Un bilan publié ne se corrige pas : une correction passera par un bilan rectificatif (à concevoir).
- Écrans web et mobiles : non.
