# Socle 27, L26 — Fin de conservation, archives, réquisitions et fin de contrat (livraison)

**État (2026-12-27)** : implémenté, essayé en local. Non validé pilote ; aucune suppression réelle n'a eu lieu hors des bases d'essai. Conception : `27_RGPD_ARCHIVES.md` (lots G6 à G8, G10). Migrations 7267, 7269, 7270 et 7271.

## Ce que fait l'établissement
| Besoin | Où |
|---|---|
| Voir ce qui a atteint sa durée, ce qui est protégé, ce qui arrive dans l'année (des nombres, jamais un nom) | Conformité, « Fin de conservation » |
| Protéger un dossier (recours, contentieux, signalement, limitation), revoir ou lever la protection | idem, « Dossiers protégés » |
| Relire un échantillon, retirer un dossier avec un motif, choisir ce qui va aux archives (tous, un sur N, initiales), valider, joindre le visa, supprimer | idem, « Relectures » |
| Bordereau d'élimination (PDF, tableur) et certificat de destruction, sans nom | idem |
| Préparer un versement (dossiers retenus ou registre des élèves d'une année close), le télécharger, noter la transmission puis l'accusé | « Archives » |
| Réquisition avec sa pièce, protection immédiate, remises, clôture | « Réquisitions » |
| Fin de contrat : export vérifié, archives remises, approbation par deux personnes | « Fin de contrat » |
| Suivre plusieurs établissements | « Mes établissements » |

## Garanties
- Rien ne se supprime sans **règle validée**, relecture ouverte, validation par **deux personnes**, visa lorsqu'il est exigé, puis mot de passe ou passkey de la personne qui lance. La tâche de fond prépare les relectures en janvier et en juillet et finit une exécution interrompue ; elle n'en lance jamais.
- Un dossier protégé, réquisitionné ou visé par une demande de droit ouverte n'entre dans aucun lot ; il est revérifié au moment de l'effacer.
- **Un élève présent ou attendu ne s'efface jamais** (`cons_eleve_present`). Un seul indice suffit : scolarité ouverte ou à venir, inscription pour une année non finie, dossier d'inscription de moins de deux ans, même rattaché à son seul nom et à sa naissance. C'est relu dans la transaction qui efface, sa fiche verrouillée : une inscription en cours de saisie est vue, ou attend. Au moindre doute, le dossier reste.
- Au même instant, la durée est recalculée avec la règle validée du jour. **Une durée allongée**, ou une règle qui garde définitivement, vaut donc aussitôt : échéances repoussées, dossiers retirés des relectures ouvertes, validées comprises. Une durée raccourcie ne déplace rien toute seule (R-RG39).
- Deux personnes valident toute suppression ; réglage `suppression_deux_personnes` (réglages d'accès, journalisé) pour l'école où une seule s'en charge. Les dossiers d'élèves en demandent toujours deux.
- Le nom d'un élève à confidentialité renforcée reste masqué à qui n'ouvre pas sa fiche, et un paquet d'archives qui le contient ne se constitue pas sans ce droit. Sa destination n'est jamais écrite dans le paquet. Relire, préparer ou télécharger laisse une trace au nom de chaque élève.
- Un dossier mis à part pour les archives ne s'efface qu'après l'**accusé de réception**. Le paquet nominatif est alors retiré de l'ENT ; bordereau, empreinte et accusé restent.
- La base ne lève ses gardes « ajout seul » que pour l'objet d'un lot en exécution (`ent_sort_final_en_cours`).
- Les fichiers du stockage partent avec leur fiche, avec reprise en cas d'échec (`cons_fichier_a_retirer`). Contrôle automatique le lendemain ; le résultat figure au certificat.
- Après une restauration, ce qui avait été supprimé ne revient pas : voir « Après une restauration ».

## Ce que l'exécution traite
| Catégorie | Objet | Effet |
|---|---|---|
| `vs.justificatif` | année d'un élève | mots d'excuse, déclarations et justificatifs supprimés, absences gardées |
| `eva.note` | année d'un élève | notes supprimées, bulletins gardés |
| `sta.stage` | stage | stage, suivi et convention supprimés |
| `scol.dossier` | élève | anonymisation : il reste une ligne « Ancien élève » |

Les autres catégories ont leur nettoyage propre ou n'ont pas d'exécuteur : elles se conservent et l'écran le dit. Pour en ajouter une : une ligne dans `GENRES` (`conservation_socles.rs`) et un essai.

## Versement aux archives
Paquet ZIP au format SEDA 2.2 (`manifest.xml` et `content/`), contrôlé sur le schéma publié. ScolIA prépare le versement ; ce n'est pas un système d'archivage électronique (R-RG23). **À vérifier avec un service d'archives réel** : accord de versement, règles de gestion et métadonnées demandées.

## Exploitation (aucune route web)
- `ent-api supprimer-etablissement <uuid>` : essai à blanc par défaut ; `--executer --nom` exige une fin de contrat approuvée. Aucune table n'est verrouillée : les autres établissements continuent de travailler. Il faut pour cela que le rôle d'administration puisse suspendre les gardes de sa transaction (`GRANT SET ON PARAMETER session_replication_role TO <rôle>`), ce qu'une base gérée peut refuser : la commande s'arrête alors sans rien supprimer, et `--bloquer-les-ecritures` accepte de faire attendre tout le monde, en maintenance. **À vérifier chez Scaleway avant la première fin de contrat.** Le rejeu après restauration marche dans les deux cas.
- `ent-api comptes-inactifs compter|prevenir|anonymiser` : comptes sans rattachement ni connexion depuis 36 mois, prévenus 30 jours avant.

## Après une restauration (R-RG22)
**Le journal des effacements** vit dans le stockage d'objets, hors de la base. Il ne porte que des identifiants, une nature et une date.
- Comptes anonymisés et établissements supprimés : un objet par effacement (`journal_effacements`), écrit **avant** de valider. Si le stockage ne répond pas, rien n'est effacé.
- Juste après la validation, un second objet confirme l'effacement (`journal_effacements_valides`). Sans lui, l'effacement n'a jamais été validé : il n'est pas rejoué et ne ferme pas l'ENT.
- Un témoin est posé dans le stockage au premier démarrage. S'il n'y est plus, ce n'est pas le bon stockage : l'ENT se ferme au démarrage. Le stockage en mémoire des essais n'en a pas.
- Fins de conservation et effacements accordés : une copie numérotée du registre de l'établissement après chaque suppression, reprise par la tâche de fond en cas de panne.

**Une base restaurée se découvre en retard sur le journal**, au démarrage puis chaque heure. Le script de restauration la marque aussi. Alors :
- l'ENT est fermé à tous, direction comprise (réponse 503) ; restent la session, l'alerte des personnels et le contrôle de fidélité `/pra/` ;
- aucune tâche de fond ne part : aucun message à une personne effacée ;
- la porte « Données réelles » ne s'ouvre pas ; elle ne s'ouvre pas non plus si le journal n'est pas lisible.

**Journal illisible au démarrage** : l'ENT s'ouvre quand même s'il a été comparé au journal il y a moins de deux heures (une panne passagère ne ferme pas les écoles). Sinon il reste fermé et rouvre seul à la première comparaison réussie, tentée toutes les 15 secondes. Une panne en cours de route ne ferme pas un ENT ouvert. Choix et cas accepté : D-344.

**Toujours restaurer par `scripts/restauration-postgres.sh`**, instantané de l'hébergeur compris (`../ent-rust-observabilite-pra.md` §2.3).

**Le geste** : `ent-api rejouer-suppressions` (essai à blanc), puis `--executer`. L'ENT rouvre seul, sans redémarrage. Un échec le laisse fermé, relancer reprend où il s'était arrêté. `--journal-perdu` réécrit le journal d'après la base quand c'est le stockage qui a été perdu ; refusé si un rejeu est attendu.

**À savoir**
- Le journal doit survivre à la base : même stockage que les fichiers, versions gardées, jamais restauré avec elle (`PRA_STOCKAGE_OBJETS.md`).
- Une suppression ne se lance pas si le registre ne peut pas être copié hors de la base. Une panne du stockage **pendant** l'exécution laisse un intervalle, jusqu'au passage suivant de la tâche, où une restauration ramènerait ce lot.
- Une panne juste entre la validation d'un effacement et sa confirmation est rattrapée à la comparaison suivante (une heure au plus). Une restauration dans cet intervalle ramènerait le compte, qui redeviendrait candidat à l'anonymisation, ou l'établissement, dont la suppression serait à relancer.
- Les purges à date fixe (visites, sanctions, demandes échues…) ne sont pas au journal : elles se refont seules, dès le premier passage des tâches.
- Une suppression faite à la main par une personne (un message, une pièce) après la sauvegarde revient avec elle, comme toute autre saisie perdue ou ramenée.

Essai : `ent-api/tests/restauration_effacements.rs` joue une vraie sauvegarde et deux vraies restaurations.

## Alerte d'urgence et mise en sûreté
La preuve d'identité se demande **après** l'envoi, dans les 30 minutes, sur le web et les applis. L'alerte est déjà partie : un refus ou un oubli ne la retient ni ne la ralentit.

## Première passkey et portails (repris de la relecture de la mise en service)
- L'écran de première passkey redemande le mot de passe après une connexion par mot de passe : le web envoyait un mot de passe vide, que le serveur refuse. Il montre aussi la consigne d'une alerte en cours, relue chaque minute.
- « Je suis en sécurité » et la page d'alerte suivent l'heure de l'établissement, outre-mer compris.
- Un personnel prépare son dossier d'arrivée même si l'ENT n'est pas encore ouvert aux personnels.

## Limites
- Les durées restent à valider par l'établissement avec son délégué à la protection des données ; sans validation, rien n'est recensé.
- Un versement est limité à 300 Mo par paquet.
- La suppression réelle d'un établissement n'a été essayée que sur une base d'essai.
