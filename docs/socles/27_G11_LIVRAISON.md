# Socle 27 — palier G11 : branchement producteur de la sortie d'élève

* Migration **2554** : `eleve_compte_suspendu` (lien compte élève mis de côté, réversible) et `eleve_diffusion_coupee` (drapeau daté).
* `conservation_ports_ent::PortsSortieEnt` : implémentation réelle de `PortsSortie`.
  * `desactiver_compte` / `reactiver_compte` : déplacent le lien `ent_eleve_compte` vers/depuis la suspension, idempotent, en une transaction.
  * `couper_diffusions` : pose le drapeau ; les producteurs de diffusion (socles 8, 16, 17) appellent `diffusions_coupees(pool, etab, eleve)` avant toute notification nominative. Ce branchement chez eux reste à faire.
  * `prevenir_famille` : renvoie une erreur explicite tant que le socle 8 n'expose pas de prévenance ; l'étape n'est donc jamais marquée faite à tort.
* Test : `tests_rgpd_g11` (suspension, rétablissement, idempotence).

## Correctifs de revue
* La réintégration rétablit aussi les diffusions coupées quand le compte n'était pas encore désactivé.

> **G12 (2026-12-24)** : `prevenir_famille` envoie réellement l'avis et la coupure des diffusions s'applique à tous les émetteurs (`27_G12_LIVRAISON.md`).
