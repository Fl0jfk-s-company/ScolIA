# Fiches 13 et 14 : petits restes (31 décembre 2026)

## Livré

- **13 D2** : exclusion de cours depuis l'appel web (travail obligatoire), « appeler la vie scolaire » depuis l'appel (DIS-325, CPE puis direction, sans nom d'élève sur l'écran verrouillé), liste de retenue imprimable (DIS-154).
- **13 D8** : suivi éducatif lisible par l'élève si le réglage `discipline.eleve_voit_suivi` est coché (défaut : non) ; entretien de suivi inscrit à l'agenda, équipe conviée (DIS-234).
- **14 (accueil, sorties), premier envoi** : alerte du soir sur les visiteurs non sortis (ACS-212, réglage `accueil.alerte_soir_heure`, 18:00) ; élève sorti à midi et pas revenu (ACS-154, réglage `sorties.retour_midi_heure`, 14:00).
- **14 AS3** : sortie anticipée calculée depuis l'emploi du temps (autorisation de la famille, restriction, délai `sorties.delai_anticipee_minutes`, 60), « peut sortir à » pour la famille, l'élève et la loge, famille prévenue une fois. **13 D8** : pastille « suivi éducatif » sur la fiche élève.
- **14 AS6** (migration 8690) : visiteur rattaché à une personne connue, homonyme d'une personne refusée à trancher, registre des livraisons (destinataire prévenu, effacement 6 mois après retrait).
- **14 AS7** (migration 8691) : élève désigné dans un fait (lu par la direction et le CPE, jamais la famille) ; un signal de danger traité entre dans la main courante.
- **14 AS8** : la direction est prévenue quand une recherche reste ouverte (réglage `accueil.recherche_escalade_minutes`, 15), photo de l'élève sur l'écran de recherche, liens vers une préoccupation ou un incident après clôture.
- **14 AS9** (migration 8692) : plans en PDF ou image, versions datées avec accusés de lecture, message aux familles après confirmation, consignes lisibles sans réseau sur mobile (hors rubrique « évacuation »).

## Reste

- 13 D7 : purge des incidents et des suivis (durées à valider avec le DPO), visa d'élimination, transfert (base légale). 13 D8 : purge des suivis (DPO). 13 D11 : observations par photo, périmètre élève mobile à décider.
- 14 AS3 : l'alerte de non-retour ne couvre que la sortie de midi (aucune heure de retour n'est saisie pour les autres sorties).
- AS6, AS9 : web seulement pour les livraisons, rapprochements, fichiers et versions.

## Vérifié

Clippy serveur (`ent-api`, toutes cibles) et web sans avertissement ; 200 tests `ent-db` ciblés (accueil, registres, fusion, RLS, structure, RGPD, emploi du temps, discipline) ; tests du cœur Android. L'application Android (écrans) et iOS ne sont pas compilées ici (pas de SDK) : à la charge de la CI.
