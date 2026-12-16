# Socle 37, lot OR4 : carnet de parcours de l'élève — livraison

Conception : `37_ORIENTATION.md` §9 ; ORI-180 à 187, R-OR23, R-OR24.

## Ce qui est fait
**Migration 2745** : 2 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Le carnet appartient à l'élève** (compte profil élève) : il écrit des entrées (réflexion, intérêt, retour d'une activité où il est inscrit, document, formation du catalogue), les modifie (version optimiste), change leur **visibilité** et les supprime (logiquement) ; il exporte l'ensemble, privé compris (ORI-186, JSON ; PDF avec le socle 27).
- **Visibilité par entrée** : privée (l'élève seul), partagée avec l'équipe (préréglage S37-03 : direction, secrétariat, professeur principal de l'élève), partagée avec la famille (responsables légaux). **Aucune lecture du privé par un tiers, quel que soit son rôle** (R-OR23) ; l'élève majeur décide seul du partage avec sa famille ; rien de privé ne devient visible à la majorité ; la vie scolaire et les professeurs non PP n'ont aucun accès.
- **Commentaires** (ORI-184) : un personnel habilité encourage ou oriente sur une entrée **partagée** ; l'élève les voit ; la famille ne voit que ceux des entrées partagées avec elle ; si l'élève retire le partage, l'entrée et ses commentaires disparaissent pour les tiers ; commentaire en **ajout seul**, jamais sur du privé ni du supprimé (garde SQL).
- Pas d'événement sur les entrées (confidentialité par conception) ; seul le commentaire d'un personnel est publié (identifiant seulement). **Aucune IA** sur le carnet (R-OR24).

**Droits** : élève (son carnet), `orientation.gerer` et professeur principal (lecture du partagé, commentaires), responsable légal (partagé famille). **Routes** : 5 sous `/orientation/carnet…`.

## Choix par défaut (D-069)
1. Pas de pièce jointe ni d'export PDF (socle 27 : stockage et export des fichiers) ; l'entrée « document » porte un titre et une note.
2. Pas d'alerte vers le 36 depuis une entrée partagée (ORI-185) : socle 36 absent ; geste explicite à ajouter avec lui.
3. Pas de journal de lecture du carnet partagé par le personnel dans ce lot (le privé n'est lisible par personne) ; à ajouter avec le journal d'accès du socle 4 si la direction le demande.
4. Reprise du carnet à un changement d'établissement : sur demande de l'élève, avec l'export ; aucune transmission automatique.
