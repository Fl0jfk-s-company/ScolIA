# Socle 30 — CH7b : base documentaire de l'établissement (livraison)

Conception : `conceptions/LOTS_IA_CH7B_CONCEPTION.md` (dossier partagé du projet).

| Couche | Livré |
|---|---|
| Base | Migration `2635_ia_documentation` : `ent_ia_documentation` (titre, public visé, extrait ≤ 20 000 caractères, auteur, validation par une **autre** personne, retrait), index plein texte français sans accent (`ent_unaccent`), RLS. Déclarée au registre des données. |
| Cœur IA | Capacité `document.rechercher` (Lecture, C0, texte non fiable) ; tâches `document.rechercher` (sans modèle) et `document.repondre` (avec modèle, repli sources seules si le modèle est coupé). |
| Serveur | `ent-db/ia_documentation.rs` : créer / valider / retirer / lister (`ia.parametrer`), rechercher (**filtre validée + non retirée + public du profil dans la requête SQL**). Routes `/ia/documents`, `/ia/documents/rechercher`, `/ia/documents/question`, `/ia/documents/{id}/valider|retirer`. |
| Sécurité | Texte contenant des consignes adressées à une IA refusé à la création ; à la réponse, chaque extrait est dans un bloc de données à nonce aléatoire, balises neutralisées ; aucun extrait trouvé = aucun appel au modèle ; journal IA sans contenu. |
| Web | `/web/assistant/documents` : question (assistant ou recherche seule), sources toujours affichées ; gestion (publier, valider, retirer) visible si le serveur accorde la liste. |
| Mobile | Hors lot (CH9). |

Limites : l'extrait est saisi par l'administration (l'extraction automatique depuis le socle 7 viendra avec le moteur D-005) ; seul le profil « personnel » est ouvert à l'assistant tant que l'AIPD n'est pas faite, le filtre par public familles / élèves est déjà en place et testé.
