package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Mon BTS (socle 51, lot PBA3-b), lecture seule ----------
// Source : `GET /postbac/bts/moi` (`ent-api/src/postbac_bts.rs`, `MonBtsVue` dans `ent-db/src/postbac_bts_credits.rs`). L'étudiant en
// BTS voit ses modes d'évaluation, les **dates** de CCF à venir (jamais une note avant le jury, S-5106), ses bénéfices d'épreuve, ses
// crédits décidés, ses attestations et ses stages. Les décisions de crédits, l'attestation, le contrôle des stages et la pondération
// restent sur le web (D-003). Le serveur répond 404 à qui n'est pas étudiant en BTS : l'écran n'affiche alors rien de particulier.

@Serializable
data class ModeBts(
    @SerialName("epreuve_code") val epreuveCode: String,
    /** `ccf` ou `ponctuel` (autres valeurs affichées telles quelles). */
    val mode: String,
    val motif: String? = null,
)

@Serializable
data class CcfBts(
    @SerialName("epreuve_code") val epreuveCode: String,
    val libelle: String,
    @SerialName("prevue_le") val prevueLe: String,
)

@Serializable
data class CreditBts(
    val code: String,
    @SerialName("unite_code") val uniteCode: String,
    val libelle: String,
    val credits: Int,
    val facultative: Boolean = false,
    /** `null` : aucune décision. `true` : acquis. `false` : retiré (avec motif). */
    val acquis: Boolean? = null,
    val motif: String? = null,
    /** Un bénéfice valide existe : le crédit est proposé, jamais appliqué seul. */
    val propose: Boolean = false,
)

@Serializable
data class CandidatureBts(
    @SerialName("candidat_id") val candidatId: String,
    @SerialName("specialite_code") val specialiteCode: String,
    val libelle: String,
    val session: Int,
    /** `scolaire`, `apprentissage`… (libellé du serveur). */
    val voie: String,
    val forme: String,
    val modes: List<ModeBts> = emptyList(),
    @SerialName("ccf_a_venir") val ccfAVenir: List<CcfBts> = emptyList(),
    val credits: List<CreditBts> = emptyList(),
    @SerialName("total_credits") val totalCredits: Int = 0,
)

@Serializable
data class BeneficeBts(
    @SerialName("epreuve_code") val epreuveCode: String,
    @SerialName("valable_jusqu_session") val valableJusquSession: Int,
    val renonce: Boolean = false,
)

@Serializable
data class AttestationBts(
    val id: String,
    @SerialName("total_credits") val totalCredits: Int,
    @SerialName("conseil_consulte_le") val conseilConsulteLe: String,
    @SerialName("delivree_le") val delivreeLe: String,
    val remplacee: Boolean = false,
)

@Serializable
data class StageBts(val libelle: String, val du: String, val au: String)

/** `GET /postbac/bts/moi`. */
@Serializable
data class MonBts(
    @SerialName("eleve_id") val eleveId: String,
    val candidatures: List<CandidatureBts> = emptyList(),
    val benefices: List<BeneficeBts> = emptyList(),
    val attestations: List<AttestationBts> = emptyList(),
    val stages: List<StageBts> = emptyList(),
)

/** Libellés et règles d'affichage (identiques au web, `ent-web-app/src/modules/postbac/bts_credits.rs`). */
object PostbacBts {
    const val CHEMIN = "/postbac/bts/moi"
    val MODULE = Module("POSTBAC_BTS", "Mon BTS", 193, "liste")

    /** Visible de l'étudiant (profil élève) ; le serveur répond 404 à qui n'est pas en BTS et reste seul juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE }

    fun libelleMode(mode: String) = when (mode) {
        "ccf" -> "Contrôle en cours de formation"
        "ponctuel" -> "Épreuve ponctuelle"
        else -> mode
    }

    /** « Acquis », « Retiré », « Proposé (à confirmer par l'équipe) » ou « Pas encore décidé ». Jamais appliqué seul. */
    fun etatCredit(c: CreditBts) = when {
        c.acquis == true -> "Acquis"
        c.acquis == false -> "Retiré" + (c.motif?.takeIf { it.isNotBlank() }?.let { " : $it" } ?: "")
        c.propose -> "Proposé, à confirmer par l'équipe"
        else -> "Pas encore décidé"
    }

    fun credits(n: Int) = if (n > 1) "$n crédits" else "$n crédit"

    fun totalCredits(c: CandidatureBts, possible: Int = c.credits.filter { !it.facultative }.sumOf { it.credits }) =
        "${c.totalCredits} crédit(s) acquis sur $possible"

    fun libelleBenefice(b: BeneficeBts) =
        if (b.renonce) "Bénéfice de l'épreuve ${b.epreuveCode} : renoncé" else "Bénéfice de l'épreuve ${b.epreuveCode} valable jusqu'à la session ${b.valableJusquSession}"

    /** `dateFr` : le conseil consulté, déjà au format d'affichage (le cœur ne connaît pas l'écran). */
    fun libelleAttestation(a: AttestationBts, dateFr: String) =
        if (a.remplacee) "Remplacée par une attestation plus récente" else "${credits(a.totalCredits)}, conseil consulté le $dateFr"
}

suspend fun ApiClient.monBts(): MonBts = get(PostbacBts.CHEMIN, MonBts.serializer())
