package fr.scolia.mobile.core

import java.security.MessageDigest
import java.util.Base64

/**
 * Socle 11, MB4c : signature d'appareil des requêtes (`X-ScolIA-Signature`, conception §5.2, R-MO48).
 * Miroir exact de `ent-api/src/mobile_signature.rs` (serveur) :
 *
 * ```
 * X-ScolIA-Signature: v1; t=<secondes Unix>; p=<0|1>; s=<signature ECDSA P-256/SHA-256 DER, base64url sans remplissage>
 * ```
 * Message signé (UTF-8, séparé par `\n`, sans `\n` final) : `SCOLIA-SIG-1`, MÉTHODE, chemin+requête tels qu'envoyés,
 * SHA-256 hexadécimal du corps, `Idempotency-Key` (ou `-`), `t`, `p`.
 */
interface SignataireAppareil {
    /** Clé publique de l'appareil (point non compressé P-256, 65 octets, base64url sans remplissage), si une clé existe. */
    fun clePublique(): String?

    /** Crée une nouvelle paire de clés non exportable (remplace l'ancienne) et rend la clé publique. */
    fun creerCle(): String

    /**
     * Signe `message` (ASN.1 DER). Si `presence`, le titulaire doit se présenter (biométrie ou code) pour ce geste ;
     * `null` s'il refuse ou si aucune clé n'existe.
     */
    suspend fun signer(message: ByteArray, presence: Boolean): ByteArray?

    /** Efface la clé (déconnexion, appareil révoqué). */
    fun effacer()

    /**
     * Clé publique de la clé **courante** (sans présence du titulaire), créée au besoin : elle signe chaque requête sans
     * rien demander à la personne. `null` : l'appareil n'en fournit pas.
     */
    fun cleCourante(): String? = null

    /** Signe avec la clé courante ; `null` tant qu'elle n'existe pas. */
    fun signerCourant(message: ByteArray): ByteArray? = null

    /** L'appareil a-t-il un verrou d'écran (condition de la session longue, R-MO9) ? */
    fun verrouConfigure(): Boolean = false
}

object SignatureAppareil {
    const val EN_TETE = "X-ScolIA-Signature"
    const val CHEMIN_ENROLEMENT = "/mobile/appareils"
    private const val PREFIXE = "SCOLIA-SIG-1"

    /** Gabarits des gestes ★ (`*` = un segment, `**` = au moins un segment) ; **même liste que le serveur** (`GESTES_SENSIBLES`). */
    val GESTES_SENSIBLES = listOf(
        "/comptabilite/achats/lots/*/valider",
        "/comptabilite/achats/paiements/**",
        "/comptabilite/achats/demandes/*/valider",
        "/comptabilite/ecritures/valider",
        "/comptabilite/fournisseurs/iban/**",
        "/comptabilite/fournisseurs/*/iban",
        "/comptabilite/fournisseurs/fusions/**",
        "/comptabilite/fournisseurs/*/fusionner",
        "/comptabilite/achats/factures/*/bon-a-payer",
        "/comptabilite/notes-frais/*/valider",
        "/comptabilite/notes-frais/*/comptabiliser",
        "/comptabilite/notes-frais/*/regler",
        "/comptabilite/regies/depenses/*/valider",
        "/comptabilite/regies/depenses/*/regulariser",
        "/comptabilite/regies/*/avance",
        "/comptabilite/regies/*/reconstitution",
        "/comptabilite/regies/*/restitution",
        "/comptabilite/pieces/*/valider",
        "/comptabilite/exercices/*/cloturer",
        "/comptabilite/exercices/*/sceller",
        "/finances/factures/*/avoir",
        "/rh/salaries/*/iban",
        "/rh/iban-demandes",
        "/rh/iban-demandes/*/decision",
        "/paiements/mandats/**",
        "/finances/foyers/*/mode-paiement",
        "/finances/paiement-en-ligne",
        "/rgpd/demandes/*/effacement/validation",
        "/assiduite/mois/*/arreter",
        "/eva/v8/periodes/*/arreter",
        "/inscriptions/dossiers/*/valider",
        "/bourses/campagnes/*/cloture",
        "/paie/**",
    )

    private val ECRITURES = setOf("POST", "PUT", "PATCH", "DELETE")

    private fun gabaritOk(gabarit: String, chemin: String): Boolean {
        val g = gabarit.trim('/').split('/')
        val c = chemin.trim('/').split('/')
        for ((i, seg) in g.withIndex()) {
            if (seg == "**") return c.size > i
            val x = c.getOrNull(i) ?: return false
            if (seg != "*" && seg != x) return false
        }
        return g.size == c.size
    }

    /** `chemin` sans chaîne de requête. */
    fun estGesteSensible(methode: String, chemin: String): Boolean {
        val p = chemin.substringBefore('?')
        return methode.uppercase() in ECRITURES && GESTES_SENSIBLES.any { gabaritOk(it, p) }
    }

    fun sha256Hex(octets: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(octets).joinToString("") { "%02x".format(it) }

    fun message(
        methode: String,
        cheminEtRequete: String,
        corps: ByteArray,
        cleIdempotence: String?,
        instant: Long,
        presence: Boolean,
    ): ByteArray = listOf(
        PREFIXE,
        methode.uppercase(),
        cheminEtRequete,
        sha256Hex(corps),
        cleIdempotence?.takeIf { it.isNotEmpty() } ?: "-",
        instant.toString(),
        if (presence) "1" else "0",
    ).joinToString("\n").toByteArray(Charsets.UTF_8)

    fun enTete(instant: Long, presence: Boolean, signature: ByteArray): String =
        "v1; t=$instant; p=${if (presence) 1 else 0}; s=" +
            Base64.getUrlEncoder().withoutPadding().encodeToString(signature)
}
