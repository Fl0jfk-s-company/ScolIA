# Socle 14 — lot AC3 « sortie anticipée » : livraison

**Statut** : implémenté, vérifié à la compilation ; scénarios `tests_accueil_ac3` joués par la CI (labo). Aucune migration.

## Ce qui est livré
* **R-AC13** une remise (AC2) hors fin de journée (`motif` ≠ `fin_de_journee`) crée dans la **même transaction** une
  situation d'assiduité `sortie_anticipee` (source `accueil`, canal `visite`, heure locale de l'établissement, origine =
  la remise : anti-doublon). L'appel du jour la voit (jamais une absence) ; les appels ouverts de l'élève sont rafraîchis
  après validation.
* **Avis aux responsables** : consommateur `ac3.accueil_sortie` sur `accueil.eleve_remis` → push aux responsables avec
  autorité parentale, texte fixe (« Votre enfant a quitté l'établissement avec une personne autorisée. »), **jamais le
  nom de la personne**, rien pour une remise de fin de journée, rien au-delà de 2 h, rejouable (clé par événement).

## Reste du socle 14 (AC3 initial)
Régimes de sortie par niveau et emploi du temps, contrôle aux portes : déjà couverts par `ent_sortie_*` (062–065) et le
badge (036) ; leur reprise dans l'écran d'accueil est du ressort du lot AC7. Suite : AC4 (PPMS, liste des présents).
