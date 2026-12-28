# Socle 28 : activation des comptes, note de livraison

Complément des lots MS2, MS3, MS6, MS7, MS9 et MS13. Migration 7266. État : codé, essais `ent-db` écrits et joués ; pas encore vu par un pilote.

## Ce qui est livré

| Action | Livraison |
|---|---|
| MSE-286, R-MSE44 | Lettres imprimées (familles ou élèves d'une classe, personnels, ou un seul compte). Le code de la lettre ne suffit jamais : second code par SMS à un mobile vérifié, sinon par courriel vérifié, sinon à l'adresse du compte. Cinq essais, trois envois, dix minutes par code. Une nouvelle lettre annule la précédente. |
| MSE-291 | Séance en classe, vingt minutes, ouverte par le professeur principal ou le secrétariat. Le code du tableau remplace le second code, pour les seuls élèves de la classe munis de leur lettre. |
| MSE-223, S-569 | Une invitation sans réponse se ferme après 60 jours (30, 60, 90 ou jamais). « Mot de passe oublié » n'active plus ce compte ; une nouvelle invitation, une lettre ou le guichet le rouvre. Le dossier ne change pas. |
| MSE-206 | Le professeur compare les moyennes d'un de ses cours avec un tableau de l'autre logiciel. Rien n'est gardé. |
| MSE-133, MSE-293 | La liste des avis non partis s'imprime ; « Prévenue par téléphone » note l'appel et retire la famille de la liste. |
| MSE-134, MSE-285 | Date conseillée pour chaque porte, d'après la prochaine rentrée. |
| MSE-139 | Dossier de mise en service en PDF : portes, preuves, étapes, journal. |
| MSE-146, MSE-149 | Chaque module dit ce qu'il attend encore (année, classes, élèves, emploi du temps, personnels). |
| MSE-221, MSE-249 | Le message envoyé aux familles se relit dans « Comptes à activer » ; fiche d'aide « Reconnaître un vrai message ». |
| MSE-224 | La console `surveiller` donne les comptes, activés et avec passkey, par établissement. |

## Défaut corrigé

Les liens d'activation périmés sont effacés un jour après leur fin (au huitième jour). La relance du dixième jour lisait leur date : elle ne partait jamais, et le compte des « invités » baissait. Les dates de première et de dernière invitation sont désormais sur le compte (`ent_user`), tenues par un déclencheur.

## Limites connues

- Sans coordonnée confirmée, le code d'activation part à l'adresse du compte, même importée : c'est déjà celle qui sert à se connecter et à récupérer l'accès. Il faut en plus avoir la lettre ; si l'adresse est fausse, la séance en classe ou le guichet prennent le relais.
- Le délai court d'un poste partagé se pose à la première page affichée après la connexion, pas à la connexion même.

- Un compte exige toujours une adresse de courriel : un élève sans adresse ne peut pas en avoir un.
- Un compte qui sert dans plusieurs établissements ne reçoit pas de lettre : son invitation passe par le courriel.
- Le code imprimé est tiré à 30^12 ; la base n'en garde que l'empreinte.
