# Sécurité post-quantique de l'ENT ScolIA

Statut au 2026-12-05. Périmètre : ENT Rust (`ent-rust/`), applis mobiles incluses. Le Next.js de production n'est pas touché.

## Le risque
Un ordinateur quantique cryptographiquement pertinent casserait la cryptographie à clé publique (RSA, courbes elliptiques : échange de clés, signatures). Le chiffrement symétrique (AES-256) et les hachages (SHA-256/512) restent solides (Grover divise la sécurité par deux : AES-256 reste à ~128 bits). Le risque immédiat pour un ENT est « intercepter maintenant, déchiffrer plus tard » : des données d'élèves captées aujourd'hui lisibles dans dix ans. Il touche l'**échange de clés** (confidentialité), pas encore les signatures (qu'on ne peut falsifier que le jour où l'ordinateur existe).

## Ce qui est possible aujourd'hui
- **Échange de clés** : standard et déployé. Hybride X25519MLKEM768 (X25519 + ML-KEM-768, FIPS 203), proposé par défaut par Chrome, Firefox, Safari récents, Cloudflare, etc. Hybride = on reste sûr si l'un des deux est cassé (posture recommandée par l'ANSSI).
- **Signatures** : ML-DSA (FIPS 204) standardisé, mais pas supporté par WebAuthn/passkeys ni par les PKI web (certificats). Rien à activer côté web aujourd'hui.

## Inventaire (crypto à clé publique)
| Usage | Où | Avant | Maintenant |
|---|---|---|---|
| TLS entrant (navigateurs, applis → API) | terminaison TLS par l'hébergeur (Scaleway) ; `ent-api` écoute en HTTP local | dépend de l'hébergeur | **À vérifier/activer côté hébergeur** (voir « Reste ») |
| TLS sortant SSO OIDC, SMS OVH | `ent-oidc`, `ent-sms` (reqwest) | rustls + ring, sans PQ | **rustls + aws-lc-rs, X25519MLKEM768 en tête** |
| TLS sortant stockage objet S3 | `ent-object` (ureq) | rustls + ring | **idem** |
| TLS sortant SMTP | `ent-mail` (lettre) | rustls + ring | **idem** |
| Passkeys WebAuthn | `ent-auth` (webauthn-rs, openssl vendored) | ES256/RS256 | inchangé : attente écosystème |
| Vérification de jetons OIDC (JWKS) | `ent-oidc` | RS256/ES256 émis par le fournisseur | inchangé : dépend du fournisseur SSO |
| Sessions web / jeton Bearer mobile | `ent-auth` | jetons opaques en base (pas de signature à clé publique) | rien à migrer |
| Mots de passe | Argon2id | symétrique/hachage | sûr |
| URL pré-signées S3 | `ent-object` (HMAC-SHA256) | symétrique | sûr |
| Applis mobiles | iOS URLSession, Android HttpsURLConnection (pile de l'OS) | TLS de l'OS | dépend de la version d'OS (voir ci-dessous) |

## Fait (cette PR)
- Nouveau crate `ent-tls` : installe rustls/aws-lc-rs comme fournisseur par défaut du processus ; X25519MLKEM768 est le premier groupe d'échange de clés (test unitaire qui le garantit). Repli automatique sur X25519 si le serveur distant ne sait pas faire hybride.
- Les clients reqwest (`ent-oidc`, `ent-sms`) et ureq (`ent-object`) prennent le fournisseur installé et retombent sur ring s'il n'y en a pas (tests, outils) ; `ent-mail` (lettre) est compilé avec aws-lc-rs. `ent-api` et `ent-web-server` l'installent au démarrage ; les outils `ent-lab` et `ent-reprise` ne l'installent pas (échange de clés classique).
- Dockerfile : `cmake` ajouté (compilation d'aws-lc-sys).
- Symétrique : AES-256 / SHA-256+ partout où il est utilisé ; aucun AES-128 ni SHA-1 pour la sécurité (SHA-1 de `ent-sms` = exigence du protocole OVH, pas une protection de confidentialité).

## Applis mobiles
Les deux applis (SwiftUI, Kotlin) n'embarquent aucune pile TLS : elles utilisent celle de l'OS. Il n'y a donc rien à coder ; le post-quantique dépend de la version d'iOS/Android de l'appareil et du serveur. **À vérifier sur appareil** avant d'affirmer qu'une version précise l'active ; ne pas ajouter de bibliothèque TLS tierce (D-062) juste pour cela. Si Android ne l'active pas, la parade est de relever la version minimale ou de basculer sur une pile qui le fait.

## Vérifié : rien à migrer côté signatures et mobile
- Signatures : `ent-oidc` ne fait que *vérifier* des jetons émis par le fournisseur SSO ; `ent-object` n'utilise que HMAC-SHA256 (symétrique). Nous n'émettons aucune signature à clé publique : rien à passer en ML-DSA aujourd'hui.
- Mobile : Android n'a plus OkHttp (D-062, `HttpsURLConnection`) et iOS utilise `URLSession` ; `network_security_config` impose déjà HTTPS et les CA système. Aucun réglage de groupe TLS n'est exposé par ces API : le mode hybride vient de l'OS.

## Reste
1. **TLS entrant** : vérifier auprès de Scaleway (load balancer / conteneurs serverless) et de tout CDN/WAF que X25519MLKEM768 est négocié ; sinon, activer l'option ou mettre un frontal qui le fait (Cloudflare, Caddy, nginx avec OpenSSL ≥ 3.5). Test prêt à l'emploi : `ent-rust/scripts/verifier_tls_pq.sh hôte` (OpenSSL ≥ 3.5). Aucune configuration de terminaison TLS n'existe dans le dépôt (l'hébergeur la porte) : rien à modifier côté code tant que l'hébergeur n'est pas confirmé.
2. **Passkeys** : WebAuthn n'a pas d'algorithme post-quantique ; attendre la spécification (FIDO/W3C) puis webauthn-rs. Les passkeys restent obligatoires (D-009) : leur risque est une falsification future, pas un déchiffrement rétroactif.
3. **Signatures internes** : aucune signature à clé publique que nous émettons aujourd'hui (jetons opaques). Si on en crée (documents signés, journaux scellés), utiliser ML-DSA en hybride avec Ed25519 ; ne pas en inventer avant besoin.
4. **Archives/champs chiffrés** : aucun chiffrement de champs à clé publique repéré ; si ajouté, AES-256-GCM avec clés symétriques, enveloppe ML-KEM si échange de clés nécessaire.
5. **Inventaire dépendances** : `openssl` (vendored, webauthn) et `ring` restent présents dans le graphe ; ils ne portent pas de TLS sortant.
6. Revoir cette page à chaque version majeure de rustls/webauthn-rs.

## Références
- ANSSI, « Transition post-quantique de TLS 1.3 » (fiche technique) : https://messervices.cyber.gouv.fr/documents-guides/transition_post_quantique_tls_1_3.pdf
- ANSSI, « Avis sur la migration vers la cryptographie post-quantique » : https://cyber.gouv.fr/sites/default/files/document/Avis%20de%20l'ANSSI%20sur%20la%20migration%20vers%20la%20cryptographie.pdf
- NIST FIPS 203 (ML-KEM), FIPS 204 (ML-DSA).
