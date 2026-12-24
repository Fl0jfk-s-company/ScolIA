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

## Tranche 2 : depuis l'appel et espace famille
- **Depuis la ligne d'appel** (professeur, vie scolaire) : bouton « Sanction ou incident » à côté de « Noter un fait » (l'observation existait déjà). Trois gestes : exclure du cours (motif écrit pour la famille, travail obligatoire, accompagnement), donner une punition (type du règlement, motif écrit pour la famille, travail facultatif), déclarer un incident (rôle de l'élève, gravité, faits internes ; fait « à l'instant », en salle de cours). Les boutons suivent les droits `punitions.donner` et `incidents.declarer` (drapeaux `punit` et `incident` de l'espace) ; le serveur juge tout (droit sur l'élève, exclusion une fois par appel et par élève, contenu du motif famille). Écriture après confirmation, clé d'intention, aucun brouillon. Fixtures `contrat/mobile/sanctions_appel/{types,exclure,punir,incident}.json`.
- **Famille** : section « Faits signalés » dans « Vie scolaire de l'enfant » (`GET /eleves/{id}/discipline/faits`) : texte rédigé pour la famille et suite décidée pour son enfant, jamais le texte interne ni un autre élève. Fixture `contrat/mobile/faits_famille/faits.json`.

## Reste de D11 (non fait ici)
- **Élève** : le serveur ne sert les faits qu'au parent (`faits_famille` refuse tout autre rôle) ; un écran élève demande une décision serveur (ce qu'un élève mineur ou majeur voit de sa propre vie scolaire). Non codé.
- Contester une punition, déposer des observations de défense, signer un suivi : web (D-003, engagent la famille).
- Repli « exclusion non transmise » (DIS-298, R-DS52), appel de retenue hors ligne court (décision sur les baux d'écriture hors ligne), ajout d'une personne à un incident et incident à plusieurs depuis le mobile.
