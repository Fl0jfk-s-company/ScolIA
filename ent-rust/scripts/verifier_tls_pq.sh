#!/usr/bin/env bash
# Vérifie qu'un hôte négocie l'échange de clés hybride X25519MLKEM768 (TLS 1.3).
# Usage : verifier_tls_pq.sh hôte[:port]   (OpenSSL >= 3.5 requis)
# Lecture seule : une simple poignée de main TLS, aucune donnée envoyée.
set -euo pipefail
cible="${1:?usage: $0 hôte[:port]}"
[[ "$cible" == *:* ]] || cible="$cible:443"
hote="${cible%%:*}"
sortie="$(openssl s_client -connect "$cible" -servername "$hote" -tls1_3 \
  -groups X25519MLKEM768 </dev/null 2>&1 || true)"
if grep -q "Negotiated TLS1.3 group: X25519MLKEM768" <<<"$sortie"; then
  echo "OK  $cible négocie X25519MLKEM768"
else
  echo "KO  $cible ne négocie pas X25519MLKEM768 (repli ou refus) :"
  grep -E "group|Cipher|error" <<<"$sortie" | head -5
  exit 1
fi
