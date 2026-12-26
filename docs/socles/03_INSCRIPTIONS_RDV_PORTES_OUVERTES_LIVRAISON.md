# Rendez-vous d'inscription et portes ouvertes — état au 2026-12-24 (vérifié en local)

Branche `claude/rdv-inscription-portes-ouvertes`, à jour d'`ENT` (bcd3d66). Aucune PR.

## Écrit
- Base : migration `6471` (créneaux, rendez-vous, portes ouvertes, liens secrets, file d'envoi ; RLS).
- Serveur : `ent-db` (`accueil_public`, `rdv_inscription`, `portes_ouvertes`), routes `ent-api/src/accueil_public.rs`,
  débit borné (`anti_abus.rs`), tâches d'envoi et de reconfirmation (`ent-api` et `ent-web-server`).
- Web : pages publiques `/web/rendez-vous-inscription` et `/web/portes-ouvertes`, écrans équipe
  `/web/inscriptions/rendez-vous` et `/web/portes-ouvertes-equipe`, menu.
- Mobile : module « Visites et rendez-vous » (Android, iOS), contrat `routes.d/accueil_visites.txt`.
- Tests : `ent-db/src/tests_accueil_public.rs` (les deux parcours de bout en bout).

## Choix
- Créneaux internes, sans Google Agenda (§10.3). PAP non demandé avant l'admission (§15.2).
- La réservation exige l'adresse vérifiée par le code de préinscription : la réservation est donc confirmée aussitôt
  (pas de réservation provisoire de 2 h).
- Le rendez-vous se rattache au dossier existant. « Dossier obligatoire » est réglable par direction, coché par défaut.
- Droits existants seulement : `inscriptions.gerer`, et `accueil.visiteurs` pour le jour J.

- Conservation réglable (1 à 60 mois, 12 par défaut) par direction et par édition ; purge horaire ; les messages sont
  vidés après envoi et supprimés après 30 jours.
- La fratrie signalée respecte la confidentialité renforcée ; les avis des familles sont réservés à `inscriptions.gerer` ;
  réglages, annulations, déplacements et export sont journalisés.

## Vérifié (Rust 1.99.0)
- `ent-db` : tests du lot (en mode RLS normal et strict), gardes RLS, `search_path`, registre, restauration, isolation SQL.
- `ent-api` : `separation`, `recette_securite_3`, contrat des routes. Deux cas de ces suites échouent quand les tests
  tournent en parallèle et passent un par un, comme en CI.
- `clippy -D warnings` (serveur et web), tests des crates web, build complet `cargo leptos` avec hydratation.
- Android : tests du cœur (568).
- Essai à l'écran sur le jeu de labo : création d'une édition, grille, ouverture, inscription d'une famille, direction et
  créneaux de rendez-vous.

## Non vérifié
- iOS (pas de Swift dans l'environnement) et module `:app` d'Android (pas de SDK) : à compiler en CI.
- La suite complète d'`ent-db` et d'`ent-api` n'a pas été rejouée, seulement les tests ci-dessus.
- La réservation d'un rendez-vous par une famille est couverte par les tests, pas rejouée à l'écran (code par e-mail).

## Reste
Rattachement des visites à l'entonnoir de contacts (INS-20, INS-23), non traité.

## Compléments du 26 décembre 2026 (manques relevés par l'inventaire)

- Formulaire : lieu de naissance et filière, affichables par campagne ; filtre par site dans la file.
- Page publique `/web/accord` : le second responsable consulte, demande un code, donne ou refuse son accord.
- Fiche élève : poser et lever une interdiction de remise ou de contact (droit `remise.interdire`).
- Dossier : avis, déport, conditions de confirmation.
- `/web/inscriptions/commissions` : conditions par campagne, séances (ordre du jour, examen, publication,
  procès-verbal) et liste d'attente par offre.
- Famille : voit la décision publiée et accepte ou refuse la place (sans cela, aucune validation possible).
- Fiche élève : le changement de classe propose aussi les classes d'une année en préparation.
- Essayé au navigateur en labo : préinscription, avis, décision, acceptation, validation, mise en classe.
  La classe 2027-2028 de l'essai a été créée par l'API : aucun écran ne crée de classe (manque connu).
- Non fait : décisions en lot depuis une séance (elles se prennent dossier par dossier), choix des membres
  d'une commission, applications mobiles pour ces écrans.
