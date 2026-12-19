package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Mon colloscope, côté étudiant de CPGE (socle 51, lot PBA4 mobile) ----------
// Source : `ent-api/src/postbac.rs` (`GET /postbac/cpge/mon-colloscope`, `MonColloscopeDto`, `MaColleDto`) et
// `ent-db/src/postbac_pba4.rs` (`cpge_mon_colloscope`). L'étudiant (compte rattaché à l'élève) voit les colles de SON trinôme dans le
// colloscope **publié**, ses camarades de trinôme, SA note et son appréciation (jamais celles des autres) et ses crédits de l'année.
// Le serveur juge tout ; lecture seule, aucun cache hors ligne (une coupure le dit). Les crédits sont attribués par une instance
// (jamais calculés ici). Le colleur saisit ses notes dans « Mes colles ».

@Serializable
data class MaColle(
    val id: String,
    @SerialName("trinome_numero") val trinomeNumero: Int,
    @SerialName("matiere_libelle") val matiereLibelle: String? = null,
    @SerialName("colleur_libelle") val colleurLibelle: String? = null,
    @SerialName("creneau_debut") val creneauDebut: String,
    @SerialName("duree_minutes") val dureeMinutes: Int,
    @SerialName("salle_libelle") val salleLibelle: String? = null,
    /** `prevue`, `faite`, `reportee` ou `annulee`. */
    val etat: String,
    @SerialName("motif_report") val motifReport: String? = null,
    val absent: Boolean? = null,
    val note: Double? = null,
    val appreciation: String? = null,
)

@Serializable
data class MonColloscopeReponse(
    val colles: List<MaColle> = emptyList(),
    val camarades: List<String> = emptyList(),
    val credits: Int? = null,
)

/** Une journée du colloscope : son libellé (« lundi 10 mars ») et ses colles dans l'ordre. */
data class JourColloscope(val jour: String, val libelle: String, val colles: List<MaColle>)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object MonColloscope {
    val MODULE = Module("MON_COLLOSCOPE", "Mon colloscope", 191, "colles")

    /** Visible de l'étudiant (profil élève) ; le serveur renvoie un colloscope vide à un compte sans trinôme. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.ELEVE }

    const val CREDITS_ANNUELS = 60

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.FRANCE)

    private fun instant(iso: String): Instant = runCatching { Instant.parse(iso) }.getOrDefault(Instant.EPOCH)

    /** Jour de Paris de la colle, « AAAA-MM-JJ » ; la chaîne d'origine si elle est illisible. */
    fun jourDe(c: MaColle): String = runCatching { instant(c.creneauDebut).atZone(PARIS).toLocalDate().toString() }.getOrDefault(c.creneauDebut)

    fun heure(iso: String): String = ColleCpge.heure(iso)

    /** Colles regroupées par jour de Paris, jours et colles dans l'ordre chronologique. */
    fun parJour(l: List<MaColle>): List<JourColloscope> =
        l.sortedBy { instant(it.creneauDebut) }.groupBy { jourDe(it) }.map { (jour, colles) ->
            JourColloscope(jour, libelleJour(jour), colles)
        }

    fun libelleJour(jour: String): String =
        runCatching { LocalDate.parse(jour).format(JOUR).replaceFirstChar { it.uppercase() } }.getOrDefault(jour)

    /** La prochaine colle à venir (prévue, à partir de `maintenant`), ou `null`. */
    fun prochaine(l: List<MaColle>, maintenant: Instant): MaColle? =
        l.filter { it.etat == "prevue" && !instant(it.creneauDebut).isBefore(maintenant) }.minByOrNull { instant(it.creneauDebut) }

    fun titre(c: MaColle) = "${c.matiereLibelle?.takeIf { it.isNotBlank() } ?: "Colle"} · ${heure(c.creneauDebut)}"

    /** « 1 h · avec M. Durand · salle B12 » : seules les informations connues. */
    fun detail(c: MaColle): String = listOfNotNull(
        Examens.duree(c.dureeMinutes),
        c.colleurLibelle?.takeIf { it.isNotBlank() }?.let { "avec $it" },
        c.salleLibelle?.takeIf { it.isNotBlank() }?.let { "salle $it" },
    ).joinToString(" · ")

    fun libelleEtat(e: String) = when (e) {
        "prevue" -> "À venir"
        "faite" -> "Faite"
        "reportee" -> "Reportée"
        "annulee" -> "Annulée"
        else -> e
    }

    /** « 14,5/20 », « Absent », « Pas encore notée » (colle faite sans note) ou « » (colle pas encore passée, reportée, annulée). */
    fun libelleNote(c: MaColle): String = when {
        c.etat != "faite" -> ""
        c.absent == true -> "Absent"
        c.note == null -> "Pas encore notée"
        else -> ColleCpge.libelleNote(NoteColle("", 1, false, c.note))
    }

    /** Le motif du report, seulement pour une colle reportée. */
    fun motif(c: MaColle): String? = if (c.etat == "reportee") c.motifReport?.takeIf { it.isNotBlank() } else null

    fun libelleCredits(credits: Int?): String = if (credits == null) "Crédits : pas encore attribués" else "Crédits : $credits sur $CREDITS_ANNUELS"

    fun trinome(r: MonColloscopeReponse): String {
        val numero = r.colles.firstOrNull()?.trinomeNumero ?: return ""
        val avec = if (r.camarades.isEmpty()) "" else " avec ${r.camarades.joinToString(", ")}"
        return "Trinôme $numero$avec"
    }
}

// ---------- Appel ----------

/** `GET /postbac/cpge/mon-colloscope` : les colles du trinôme à partir de `depuis` (« AAAA-MM-JJ » ; 14 jours avant aujourd'hui par défaut côté serveur). */
suspend fun ApiClient.monColloscope(depuis: String? = null): MonColloscopeReponse =
    get(if (depuis == null) "/postbac/cpge/mon-colloscope" else "/postbac/cpge/mon-colloscope?depuis=${ApiClient.q(depuis)}", MonColloscopeReponse.serializer())
