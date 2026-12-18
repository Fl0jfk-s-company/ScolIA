# Socle 23, lot B5 — quatre trames prêtes du bulletin (livraison)

Module pur `domain-eleve::bulletin_trame` (aucune migration, aucune lecture en base) : un modèle de bulletin déjà filtré entre, un PDF déterministe (`ent-pdf`, police incorporée) et son empreinte sortent.

**Fait** : trames collège, lycée GT, lycée pro, sans note ; prénom d'usage (R-V36) ; moyenne du groupe et min/max masqués sous 5 élèves (R-V30) ; « accompagnements » imprimés dans l'exemplaire famille seulement (R-V37) ; aucune sanction ni mention financière ni adresse (absence de champ + test sur le texte) ; refus (jamais de troncature) des textes trop longs ; bilan de fin de cycle non visé refusé (CC-28) ; glossaire limité aux termes imprimés (M-640) ; aperçu avec bandeau « non publié » ; accents justes (« Nguyễn »), 14 tests.

**Limites assumées** : le moteur n'écrit ni PDF/A ni PDF balisé (PDF/UA) : la version accessible reste la vue en ligne ; filigrane diagonal remplacé par le bandeau d'en-tête ; l'ancien `evaluations_bulletin::rendre_bulletin_pdf` n'est pas encore remplacé (branchement = lot B6, qui fournira instantané 21, synthèses 22 et examen B4).
