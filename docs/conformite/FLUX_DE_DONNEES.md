# Registre des flux de données avec l'extérieur (socle 9, lot X19)

État **provisoire** : établi à partir du code, pas encore confronté au texte intégral du cadre de référence des ENT (démarche D-1). La liste affichée sur `/web/exports/officiels` suit ce tableau.

| Sens | Données | Canal | Qui peut | Trace |
|---|---|---|---|---|
| Entrée | Élèves et responsables (tableur `scolia_eleves`, SIECLE) | dépôt d'un fichier | `imports.appliquer` | lot d'import, événements |
| Entrée | Structure et personnels (STS-web) | dépôt d'un fichier | `imports.appliquer`, `personnels.gerer` | lot d'import |
| Entrée | Calendrier scolaire, agenda (.ics) | dépôt d'un fichier | structure, `agenda.evenements.creer` | journal de l'agenda |
| Entrée | Compte rendu de la banque (pain.002) | dépôt d'un fichier | `facturation.gerer` | rejets de prélèvement |
| Sortie | LSL, LSU, Notanet, Parcoursup, ONDE (fichiers de travail, non homologués) | téléchargement | `exports.officiels` | registre des exports, journal des accès |
| Sortie | Annuaire OneRoster 1.1 et Microsoft SDS v2.1 (ni responsables, ni élèves protégés) | téléchargement | `exports.officiels` et `eleves.exporter` | registre des exports, journal des accès |
| Sortie | Paquet de réversibilité (données métier, sans santé, messagerie, paie ni comptes) | téléchargement | `echanges.reversibilite` | journal des accès |
| Entrée | Relevés bancaires camt.053, camt.054 et CSV | dépôt d'un fichier | `facturation.gerer`, comptabilité | relevé conservé, journal |
| Sortie | Prélèvements et virements SEPA | fichier remis à la banque | comptabilité | lots de prélèvement |

Aucun flux automatique (SFTP, service web) n'est actif. Le GAR, l'AAF et la fédération d'identité restent bloqués par des conventions non signées.
