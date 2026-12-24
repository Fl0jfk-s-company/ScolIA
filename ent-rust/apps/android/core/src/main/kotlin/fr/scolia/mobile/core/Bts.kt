package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Mon BTS (socle 51, lot PBA3-b) ----------
// Source : `ent-api/src/postbac_bts.rs` (`GET /postbac/bts/moi`, `GET /postbac/bts/attestations/{id}/pdf`) et
// `ent-db/src/postbac_bts/suite.rs` (`MonBts`). L'étudiant voit ses épreuves et leur mode, les dates de CCF à venir (jamais les
// notes avant le jury), ses crédits, ses notes conservées, ses stages et ses attestations. Lecture seule, aucun cache hors ligne.

@Serializable
data class ModeMonBts(
    @SerialName("epreuve_code") val epreuveCode: String,
    val libelle: String,
    @SerialName("coefficient_centiemes") val coefficientCentiemes: Int,
    val mode: String? = null,
)

@Serializable
data class CcfMonBts(val libelle: String, @SerialName("prevue_le") val prevueLe: String)

@Serializable
data class CreditMonBts(@SerialName("unite_code") val uniteCode: String, val libelle: String, val credits: Int, val acquis: Boolean)

@Serializable
data class BeneficeMonBts(
    @SerialName("epreuve_code") val epreuveCode: String,
    @SerialName("note_centiemes") val noteCentiemes: Int,
    @SerialName("valable_jusqu_session") val valableJusquSession: Int,
    @SerialName("renonce_le") val renonceLe: String? = null,
)

@Serializable
data class AttestationMonBts(
    val id: String,
    @SerialName("total_credits") val totalCredits: Int,
    @SerialName("delivree_le") val delivreeLe: String,
    val remplacee: Boolean = false,
)

@Serializable
data class StageMonBts(val libelle: String, val du: String, val au: String)

@Serializable
data class DossierBts(
    @SerialName("candidat_id") val candidatId: String,
    @SerialName("eleve_nom") val eleveNom: String? = null,
    val specialite: String,
    val session: Int,
    val voie: String,
    val forme: String,
    val modes: List<ModeMonBts> = emptyList(),
    @SerialName("ccf_a_venir") val ccfAVenir: List<CcfMonBts> = emptyList(),
    val benefices: List<BeneficeMonBts> = emptyList(),
    val credits: List<CreditMonBts> = emptyList(),
    @SerialName("total_credits") val totalCredits: Int = 0,
    val attestations: List<AttestationMonBts> = emptyList(),
    val stages: List<StageMonBts> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object MonBts {
    val MODULE = Module("MON_BTS", "Mon BTS", 179, "liste")

    /** Visible de l'étudiant et des familles (le serveur ne donne aux titulaires que leurs enfants mineurs). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.ELEVE || it.profil == Profil.FAMILLE }

    const val CREDITS_DIPLOME = 120

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val MOMENT: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM 'à' HH'h'mm", Locale.FRANCE)
    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.FRANCE)

    fun libelleVoie(v: String) = when (v) {
        "scolaire" -> "Voie scolaire"
        "apprentissage" -> "Apprentissage"
        "formation_continue" -> "Formation continue"
        "distance" -> "Enseignement à distance"
        "individuel" -> "Candidature individuelle"
        else -> v
    }

    fun libelleMode(m: String?) = when (m) {
        "ccf" -> "Contrôle en cours de formation"
        "ponctuel" -> "Examen ponctuel"
        "benefice" -> "Note conservée"
        "dispense" -> "Dispense"
        null -> "Mode à fixer"
        else -> m
    }

    /** Centièmes à la française (« 12,50 »). */
    fun centiemes(n: Int) = "${n / 100},${(n % 100).toString().padStart(2, '0')}"

    fun moment(iso: String): String =
        runCatching { Instant.parse(iso).atZone(PARIS).format(MOMENT).replaceFirstChar { it.uppercase() } }.getOrDefault(iso)

    /** Jour « 3 juin 2027 » d'une date ou d'un instant. */
    fun jour(iso: String): String = runCatching { LocalDate.parse(iso.take(10)).format(JOUR) }.getOrDefault(iso)

    fun titre(d: DossierBts) = (d.eleveNom?.let { "$it · " } ?: "") + "${d.specialite} · session ${d.session}"

    fun sousTitre(d: DossierBts) = "${libelleVoie(d.voie)}, forme ${d.forme}"

    fun libelleCredits(total: Int) = "Crédits : $total / $CREDITS_DIPLOME"
}

/** `GET /postbac/bts/moi`. */
suspend fun ApiClient.monBts(): List<DossierBts> = get("/postbac/bts/moi", ListSerializer(DossierBts.serializer()))

/** PDF d'une attestation : en mémoire seulement ; le serveur juge le droit (404 neutre sinon). */
suspend fun ApiClient.attestationBtsPdf(id: String): ByteArray = getOctets("/postbac/bts/attestations/${ApiClient.seg(id)}/pdf")
