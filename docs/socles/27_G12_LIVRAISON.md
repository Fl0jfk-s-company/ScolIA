# Socle 27 — palier G12 : accès après la sortie, effacement validé par deux personnes

Suite des préalables écrits en G7. Migrations **6468** et **6469** ; code : `conservation_sortie.rs`, `conservation_ports_ent.rs`, `conservation_effacement.rs`, `conservation_effacement_ent.rs`, `conservation_taches.rs` (ent-db), `rgpd_effacement.rs` (ent-api), `modules/sorties_acces` et `modules/rgpd_droits/effacement.rs` (web).

## 1. Sortie d'un élève
- **Réglage de l'établissement** (`cons_reglage_sortie`) : compte de l'élève et accès de la famille fermés *n* mois après la sortie (0 à 24, 3 par défaut), avis à la famille (oui par défaut). Écran « Accès après la sortie » (`/web/conservation/sorties`) : réglage (`conservation.regles.proposer`), liste (`eleves.sortie` ou `conformite.lire`), dates choisies à la main pour un élève avec motif (`eleves.sortie`) : fermer, prolonger, rouvrir.
- **Dès la sortie** : l'élève et ses proches ne reçoivent plus les avis du quotidien. Un déclencheur sur `ent_notification` et `ent_notification_envoi` l'applique à tous les émetteurs. Argent, documents, discipline, messagerie et demandes de droits continuent (`ent_diffusion_essentielle`). Le personnel n'est jamais concerné.
- **À la date de fermeture** : le compte de l'élève est détaché, son adhésion fermée seulement si son rôle est « élève », ses sessions de cet établissement révoquées. L'espace famille de cet enfant se ferme par les vues `ent_eleve_lien_famille` et `ent_eleve_lien_rubrique` ; le lien de responsabilité, le compte du parent et ses factures demeurent.
- **Retour** : constaté à la réinscription et par la tâche horaire. Tout se rouvre, y compris pour les objets rattachés à l'élève (`cons_echeance.eleve_id`), qui sortent des lots. `SortieVue.dossier_elimine` signale un dossier déjà détruit.
- **Changement de comportement** : avant G12, la sortie détachait le compte sur-le-champ. Le réglage à 0 mois rétablit cela.
- **Décès** : compte fermé le jour même, aucun avis envoyé, l'accès des parents ne se ferme pas seul.

## 2. Effacement accordé
- Section « Effacement » de la fiche d'une demande dont le droit est accordé, en tout ou partie. Une personne **prépare** (`droits.traiter`), **une autre valide** (`droits.arbitrer`, fiche de personne différente) ; la validation exécute aussitôt. La base refuse l'état « exécuté » sans validation.
- Données effaçables : photos ; anciennes coordonnées ; avis du quotidien ; devenir après le départ. L'écran liste ce qui se conserve et pourquoi.
- **Gel relu au dernier moment** : `cons_verrou_destruction` met en attente tout nouveau gel, gel de discipline, réquisition ou demande de droit pendant la destruction ; `cons_effacement_blocage` relit ensuite les gels et les autres demandes ouvertes. Effacement et preuve sont dans la même transaction.

## 3. Tâche horaire
`tache_conformite` : gels des demandes, retours, étapes de sortie échues, reprise des effacements **déjà validés**. `ENT_TACHE_CONFORMITE=0` l'arrête.

## 4. Préalables de G7
| Préalable | État |
|---|---|
| Exécuteur : aucune table `cons_*`, délai maximal | délai de 120 s (`conservation_execution.rs`) |
| Retour par la réinscription ordinaire | fait |
| Retour après destruction | signalé (`dossier_elimine`), pas refusé |
| Autres objets de l'élève | fait (`cons_echeance.eleve_id`) |

## 5. Limites
- **La destruction par lots reste débranchée** (R-RG2) : aucune tâche ni route ne l'exécute.
- Un effacement qui vise un parent ou un agent se traite à la main avec le délégué.
- Le fichier d'une photo est retiré du stockage par le balayage quotidien des objets sans fiche, pas dans la transaction.
- Mobile : pas d'écran ; ces gestes de direction se font sur le web (D-003). La validation d'un effacement figure tout de même parmi les gestes signés : un jeton mobile sans signature ne peut pas la déclencher.
