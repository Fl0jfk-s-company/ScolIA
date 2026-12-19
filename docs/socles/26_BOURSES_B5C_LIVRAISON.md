# Socle 26, lot B5c : membres de la commission du fonds social (livraison)

- **Droit** `bourses.commission_lire` (nouvelle action, établissement, **en fin de catalogue**, donnée à aucun rôle) : il découle de l'appartenance à `brs_fonds_membre`, contrôlée par le service. Le catalogue des actions le nomme pour l'audit et les écrans de droits ; il n'est pas attribuable par un rôle.
- **Membres** : seuls des comptes déjà présents dans l'établissement (représentant de parents, personnel…) peuvent être désignés ; aucun compte ni rôle n'est créé. Désignation et retrait par la gestion (`bourses.gerer`) ; retrait définitif.
- **Lecture** : `GET /moi/commission/fonds` (mes fonds) et `GET /moi/commission/fonds/{id}/demandes` : même vue que la commission pseudonymisée (référence opaque, cible, montants, motif codé), **jamais l'élève**. Pas d'export ni de CSV. Non-membre, membre retiré ou autre fonds : « introuvable ».
- **Journal** : chaque lecture ajoute une ligne (`brs_fonds_consultation` : compte, fonds, nombre de lignes, heure), jamais modifiée ni effacée ; relue par la gestion (`GET /bourses/fonds/{id}/consultations`).
- **Web** : section « Membres de la commission » (liste, désignation par identifiant de compte, retrait, journal) dans `/web/bourses/fonds`.
- **Hors lot** : écran « Ma commission » pour le membre (web et mobile), recherche de compte par nom pour la désignation, notification au membre désigné.
- **Test** : `un_membre_de_la_commission_lit_la_vue_pseudonymisee_et_chaque_lecture_est_journalisee` (base, CI seulement). Tests d'`ent-auth` verts en local (catalogue, position des droits, compteurs).
