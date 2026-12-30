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

## Tranche 3 : élève, contestation, coupures (non compilé, non testé en local)
- **Élève** : module « Ma discipline », limité aux procédures qui lui sont adressées (seule donnée que le serveur sert à un compte élève).
- **Famille** : contestation écrite d'une punition quand le serveur la dit `contestable`, après confirmation.
- **Exclusion non transmise** (réseau ou erreur 5xx) : consigne (garder l'élève ou le faire accompagner, prévenir la vie scolaire) et rappel sur l'écran d'appel, en mémoire seulement. Interprétation mobile de DIS-298 : le texte de R-DS52 n'est pas sur cette branche.
- **Retenue hors ligne** : liste ouverte avec réseau ; pointages sans noms gardés chiffrés jusqu'à minuit ; à l'envoi, la séance est relue et seuls les élèves encore sans pointage partent. Envoi manuel.

## Reste de D11 (non fait ici)
- **Élève** : punitions, retenues et faits demandent une décision et une route serveur (vérifié le 27/12 : le serveur les réserve au représentant légal, rien n'est contourné côté mobile ; la décision reste à prendre).
- Observations de défense : **faites sur mobile** (famille et élève destinataire, voir `72_MOBILE_MANQUES_LIVRAISON.md`). Signature d'un suivi : web. Ajout d'une personne à un incident et incident à plusieurs depuis le mobile : non fait.

## Ajout du 30/12 : alertes de vigilance

Sur mobile (Android et iOS), la vie scolaire voit dans « File discipline » les alertes ouvertes avec leurs raisons, les prend en charge et les clôt avec une suite de la liste fermée. Le nom et la classe de l'élève ne sont donnés par le serveur qu'à un lecteur qui voit l'élève et n'en est pas un responsable.

## Reste : observations par photo (30/12)

Non fait : la famille et l'élève déposent leurs observations en texte seulement. La conception (`13_DISCIPLINE.md`, « Mobile (socle 11) ») prévoit le dépôt par photo ; il faut d'abord une voie de dépôt de fichiers par les familles dans le domaine disciplinaire du socle 7 (contrôle du fichier, droits de lecture), qui n'existe pas.
