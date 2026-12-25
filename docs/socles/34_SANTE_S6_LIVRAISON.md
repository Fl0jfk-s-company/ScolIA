# Socle 34 santé, lot S6 (N-1) « Statut vaccinal d'admission » : livraison

**Conception de référence :** `34_SANTE.md` §10.9, §14.11 ; SAN-250, SAN-251 ; CSP R3111-8.
**Migration :** `6441_sante_s6_vaccination_admission` (réserve 6410–6489 du socle 34, au-dessus de 6440) ; `MIGRATION_TAG` passe à 6441.

| Besoin | Ce que fait ScolIA |
|---|---|
| Statut d'admission (SAN-250) | Conforme, provisoire jusqu'au [3 mois au plus] ou non conforme, saisi par le secrétariat (`inscriptions.gerer`) ou l'infirmerie du cercle. **Aucune valence ni date de vaccin** (N-2). Un nouveau statut remplace le précédent sans l'effacer (ajout seul) ; le même statut deux fois est refusé. |
| Alerte d'échéance (SAN-251) | Liste des provisoires échues ou à 14 jours, et des non conformes (statut courant seulement), pour le secrétariat, l'infirmerie et la direction (module santé). |
| Traces | Chaque lecture est tracée (catégorie `vaccination`) avant d'être servie. |

Routes : `GET /sante/vaccination/echeances`, `GET` et `PUT /sante/vaccination/eleves/{id}`. `no-store`, fermées en N-0.

## Défauts prudents (D-069)
- Pas de nouvelle action de droits (fichier du catalogue partagé) : écriture par `inscriptions.gerer` ou cercle infirmier, lecture en plus par `sante.module.lire`. La direction porte déjà `inscriptions.gerer` : elle peut donc saisir un statut.
- Pas de notification automatique à l'échéance (socle 8) : la liste se consulte ; l'envoi viendra avec le port de notification.
- Campagnes HPV et méningocoques (SAN-253 à 255) : dépendent des socles 18 et 19, hors lot.
