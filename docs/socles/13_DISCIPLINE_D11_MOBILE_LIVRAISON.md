# Discipline D11 — retenues et exclus de cours, mobile (première tranche, livraison)

**Statut : implémenté et testé en local (cœur Kotlin, contrat Rust) ; écrans Compose et SwiftUI vérifiés par la CI. Ni validé ni prêt pilote.**

## Périmètre de cette tranche
Trois modules du registre mobile, Android et iOS, sur des routes serveur D2 déjà versées (aucune route nouvelle) :

| Module | Ordre | Droit d'affichage | Contenu |
|---|---|---|---|
| Retenues (DIS-144, DIS-154) | 126 | `discipline.retenues.gerer` ou `punitions.donner` | séances des 7 prochains jours ; appel (présent, en retard, absent, excusé ; travail rendu) ; enregistrement après confirmation ; clôture |
| Exclus de cours (DIS-146) | 127 | `discipline.retenues.gerer` ou `localisation.poser` | élèves exclus du jour, « pas encore arrivés » en premier ; confirmation de l'arrivée |
| File discipline (DIS-128) | 129 | `discipline.incidents.traiter` | incidents ouverts (gravité immédiate d'abord, ordre du serveur) ; prise en charge après confirmation ; ni nom d'élève ni texte de faits |

## Règles tenues
- La liste du surveillant ne porte ni motif ni donneur (R-DS5) ; l'exclusion ne montre que le travail à faire.
- Le serveur juge tout (séances visibles, pointage hors séance, séance déjà tenue) ; son refus s'affiche tel quel puis l'état est relu.
- Une absence à une retenue n'est pas une absence d'assiduité : l'écran le rappelle.
- Écritures après confirmation, avec clé d'idempotence par intention ; coupure réseau : message dédié, pas de rejeu aveugle.
- Lecture directe, aucune copie hors ligne ; écran masqué en capture sur iOS, dialogue sécurisé sur Android.

## Contrat
Fixtures `contrat/mobile/retenues_aed/{seances,liste}.json`, `contrat/mobile/exclusions_cours/exclusions.json` et `contrat/mobile/file_discipline/file.json`, produites par les tests `ent-types` `discipline_d2::tests_contrat_mobile` (nouveau type `ExclusionVueDto`) et `discipline_d1::tests_contrat_mobile` et décodées par les vrais clients Kotlin et Swift. Les pointages et arrivées répondent sans corps : testés avec un faux serveur.

## Reste de D11 (non fait ici)
Observation : déjà couverte par « Noter un fait » (NoterFait). Incident, punition et exclusion de cours depuis l'appel (professeur) ; avis famille, retenue à venir, procédure (famille et élève) ; repli « exclusion non transmise » (DIS-298, R-DS52) ; appel de retenue hors ligne court (demande une décision sur les baux d'écriture hors ligne).
