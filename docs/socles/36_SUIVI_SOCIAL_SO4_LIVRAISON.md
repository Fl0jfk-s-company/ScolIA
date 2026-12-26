# Socle 36 (suivi social), lot SO4 — demandes et rendez-vous : livraison

**Date :** 2026-12-13. **Branche :** `claude/project-thread-2qenw1-so36-so2`, partie de la 542 ; à rebaser sur ENT dès l'entrée de la 542. **Migration :** **2725**, en fin de `migrate.rs` (règle 38).

## Livré
* **« Je voudrais parler à quelqu'un »** (SOC-150, SOC-152) : l'élève (droit `suivi.demande.emettre`, par défaut le profil élève) choisit la psychologue, l'assistant social, l'infirmerie, la vie scolaire ou un **adulte de confiance** de la liste de l'établissement ; **aucun motif exigé**, message libre facultatif et scellé ; case « pour un camarade » sans nom obligatoire (CSOC-36). Aucun avis aux parents. R-SOC6 (aucune notification) est remplacé par un avis neutre au destinataire, sans contenu (proposé, réglable).
* **Réponse hors horaires** (SOC-160, CSOC-28) : à l'écran, avant l'envoi, une réponse humaine préécrite avec le 15, le 3114 et le 3018. Aucune analyse du contenu (R-SOC20).
* **Traitement** (SOC-153, droit `suivi.demande.traiter`, par défaut psychologue, infirmerie, CPE) : un destinataire voit les demandes de sa fonction, de son cercle social ou celles où il est nommé adulte de confiance ; tout autre reçoit « introuvable ». Prise en charge (une fois), réponse scellée lue par l'élève seul, redirection vers une autre fonction (jamais vers un adulte nommé), clôture (une fois). Lecture et gestes tracés au journal d'accès (R-SOC17).
* **Vue de l'élève** : ses demandes, « lue le … », les réponses, ses rendez-vous ; jamais les redirections ni les notes internes. Invisible des parents.
* **Rendez-vous** (SOC-154, SOC-156, SOC-158 ; niveau 1 requis ; droit `suivi.rdv.gerer`, par défaut psychologue) : créneau proposé dans le futur (4 h au plus), pas de chevauchement pour un même professionnel (contrainte d'exclusion), l'élève confirme ou refuse, le professionnel annule ou note tenu ou absent (après l'heure). États jamais en arrière (déclencheur). Aucun avis à la famille.
* Routes `/suivi/demandes/...` et `/suivi/rdv/...` (sans cache). Tables SO2, SO3 et SO4 portant `eleve_id` déclarées au registre de fusion (« reste sur la fiche »).

## Écrans web
* `/web/suivi/parler` (élève) : numéros d'urgence et promesse de confidentialité avant le formulaire, demande, « mes demandes », confirmation ou refus d'un rendez-vous.
* `/web/suivi/demandes` (destinataires) : file, message, prise, réponse, redirection, clôture, proposition de rendez-vous, agenda (annuler, tenu, absent).
* Pas d'entrée de menu (point chaud `navigation.rs`). Pas de mobile : la conception le place en SO10.

## Vérifié, non vérifié
Vérifié : clippy `-D warnings` (ent-db, ent-api, ent-web-app, ent-web-api), tests `migrat`, `registre_donnees`, `ent-auth`, `domain-eleve` (fusion), 5 tests web du module, migration rejouée deux fois sur PostgreSQL 16, `cargo fmt` du frontend.
Non vérifié localement : les 3 scénarios labo (`tests_suivi_so4.rs`, compilation `labo` impossible faute de mémoire) ; ils tournent en CI du cluster.

## Hors du lot
Billet de sortie neutre à l'appel (socle 12, SOC-155, R-SOC7), occupation de l'agenda (socle 19), convocation de famille (SOC-157), demande d'une famille (SOC-151), permanences multi-établissements (SOC-159), notification de l'élève (aucune par conception), mobile (SO10).
