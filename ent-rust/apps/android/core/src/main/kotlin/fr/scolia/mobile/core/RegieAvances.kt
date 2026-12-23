package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Régie d'avances (socle 48, CG4b) : le régisseur désigné saisit ses dépenses et photographie les justificatifs ----------
// Sources : `ent-api/src/comptabilite_regie.rs`. Le régisseur (droit `regie.depenser`) voit sa régie, saisit une petite dépense (plafond
// par dépense, espèces attendues) et dépose la photo du ticket dans le délai de la régie (48 h par défaut). La création de la régie, l'avance,
// la validation des dépenses et la clôture restent sur le web (D-003). Le serveur juge tout : plafonds, délai, droits.

/** `GET /comptabilite/regies` : la régie du régisseur, avec ses soldes. Montants en centimes. */
@Serializable
data class RegieMobile(
    val id: String,
    val code: String,
    val libelle: String,
    /** `active` ou `close`. */
    val etat: String,
    @SerialName("plafond_depense_centimes") val plafondDepenseCentimes: Long,
    @SerialName("delai_justificatif_heures") val delaiJustificatifHeures: Int,
    @SerialName("especes_attendues_centimes") val especesAttenduesCentimes: Long,
    @SerialName("disponible_depense_centimes") val disponibleDepenseCentimes: Long,
    @SerialName("nb_a_justifier") val nbAJustifier: Int = 0,
    @SerialName("nb_en_retard") val nbEnRetard: Int = 0,
    @SerialName("avance_consentie") val avanceConsentie: Boolean = false,
)

/** `GET /comptabilite/regies/depenses` : une dépense du régisseur. */
@Serializable
data class DepenseRegieMobile(
    val id: String,
    @SerialName("regie_id") val regieId: String,
    val numero: String,
    @SerialName("date_depense") val dateDepense: String,
    @SerialName("montant_centimes") val montantCentimes: Long,
    val libelle: String,
    val commercant: String? = null,
    /** `a_justifier`, `a_valider`, `validee`, `refusee`, `regularisee` ou `annulee`. */
    val etat: String,
    @SerialName("echeance_justificatif") val echeanceJustificatif: String,
    @SerialName("a_justificatif") val aJustificatif: Boolean = false,
    @SerialName("en_retard") val enRetard: Boolean = false,
    val motif: String? = null,
)

/** Photo du justificatif : octets en base64 ; le serveur décide du type réel. */
@Serializable
data class FichierRegieBody(
    val nom: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("contenu_base64") val contenuBase64: String,
)

/** `POST /comptabilite/regies/{id}/depenses`. */
@Serializable
data class SaisirDepenseRegieBody(
    @SerialName("date_depense") val dateDepense: String,
    @SerialName("montant_centimes") val montantCentimes: Long,
    val libelle: String,
    val commercant: String? = null,
    val fichier: FichierRegieBody? = null,
)

@Serializable
data class DeposerJustificatifRegieBody(val fichier: FichierRegieBody)

/** Régie d'avances : visible du seul personnel qui détient `regie.depenser` (le serveur juge chaque appel). */
val MODULE_REGIE_AVANCES = Module("REGIE_AVANCES", "Régie d'avances", 250, "liste")

val DECLARATION_REGIE_AVANCES = declarer(MODULE_REGIE_AVANCES) { it.profil == Profil.PERSONNEL && it.aEtablissement("regie.depenser") }

object RegieAvances {
    /** `1250` → « 12,50 € » : arithmétique entière, jamais de flottant. */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val a = kotlin.math.abs(centimes)
        return "$signe${a / 100},${(a % 100).toString().padStart(2, '0')} €"
    }

    /** « 12,5 », « 12.50 » ou « 12 » → centimes ; `null` si la saisie n'est pas un montant positif à deux décimales au plus. */
    fun centimes(saisie: String): Long? {
        val s = saisie.trim().replace(" ", "").replace("€", "").replace('.', ',')
        if (s.isEmpty()) return null
        val (e, d) = if (',' in s) s.substringBefore(',') to s.substringAfter(',') else s to ""
        if (e.isEmpty() || e.length > 9 || !e.all { it in '0'..'9' } || d.length > 2 || !d.all { it in '0'..'9' }) return null
        val v = e.toLong() * 100 + d.padEnd(2, '0').toLong()
        return v.takeIf { it > 0 }
    }

    fun libelleEtat(etat: String) = when (etat) {
        "a_justifier" -> "Justificatif attendu"
        "a_valider" -> "À valider"
        "validee" -> "Validée"
        "refusee" -> "Refusée"
        "regularisee" -> "Régularisée"
        "annulee" -> "Annulée"
        else -> etat
    }

    /** La photo se dépose tant que la dépense n'est ni validée, ni régularisée, ni annulée. */
    fun justifiable(d: DepenseRegieMobile) = d.etat == "a_justifier" || d.etat == "a_valider" || d.etat == "refusee"

    /** Contrôle de saisie avant envoi : le serveur juge aussi (plafond, espèces, date). */
    fun depenseValide(montant: String, objet: String): Boolean = centimes(montant) != null && objet.trim().let { it.isNotEmpty() && it.length <= 200 }

    fun resume(r: RegieMobile): String =
        if (!r.avanceConsentie) "Avance non consentie : voir la comptabilité."
        else "Espèces attendues ${euros(r.especesAttenduesCentimes)} ; dépense possible jusqu'à ${euros(r.disponibleDepenseCentimes)}."

    /** Alerte en mots : jamais la seule couleur. */
    fun alerte(r: RegieMobile): String? =
        if (r.nbEnRetard > 0) "${r.nbEnRetard} justificatif(s) en retard : aucune nouvelle dépense tant qu'ils manquent (délai de ${r.delaiJustificatifHeures} h)." else null

    fun detail(d: DepenseRegieMobile): String = listOfNotNull(
        d.commercant?.takeIf { it.isNotBlank() },
        if (d.enRetard) "justificatif en retard" else null,
        d.motif?.takeIf { it.isNotBlank() },
    ).joinToString(" — ")

    fun encoder(octets: ByteArray): String = java.util.Base64.getEncoder().encodeToString(octets)
}

suspend fun ApiClient.regiesAvances(): List<RegieMobile> = get("/comptabilite/regies", ListSerializer(RegieMobile.serializer()))

suspend fun ApiClient.depensesRegie(regieId: String): List<DepenseRegieMobile> =
    get("/comptabilite/regies/depenses?regie_id=${ApiClient.q(regieId)}", ListSerializer(DepenseRegieMobile.serializer()))

/** `POST /comptabilite/regies/{id}/depenses` (201). `cle` rejouée après une coupure : aucune dépense en double. */
suspend fun ApiClient.saisirDepenseRegie(regieId: String, corps: SaisirDepenseRegieBody, cle: String? = null): DepenseRegieMobile =
    post("/comptabilite/regies/${ApiClient.seg(regieId)}/depenses", json.encodeToString(SaisirDepenseRegieBody.serializer(), corps), DepenseRegieMobile.serializer(), cle = cle)

/** `POST /comptabilite/regies/depenses/{id}/justificatif`. */
suspend fun ApiClient.deposerJustificatifRegie(depenseId: String, fichier: FichierRegieBody, cle: String? = null): DepenseRegieMobile =
    post(
        "/comptabilite/regies/depenses/${ApiClient.seg(depenseId)}/justificatif",
        json.encodeToString(DeposerJustificatifRegieBody.serializer(), DeposerJustificatifRegieBody(fichier)),
        DepenseRegieMobile.serializer(),
        cle = cle,
    )
