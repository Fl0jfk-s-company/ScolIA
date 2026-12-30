package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Internat, côté famille (annoncer une absence) et côté surveillant (attendu de la nuit) — socle 41 ----------
// Sources : `ent-types/src/internat_sorties.rs` (`AbsenceAnnonceDto`, `AbsenceDto`), `ent-types/src/internat_nuit.rs`
// (`AttenduDto`), routes `GET /internat/eleves/{id}/absences`, `POST /internat/absences`, `GET /internat/nuits/{nuit}/attendu`.
// Le serveur juge (lien parent-enfant, heure limite, qualité du titulaire, périmètre du surveillant) ; l'appli ne calcule
// aucune règle. Un élève protégé n'est jamais nommé. Rien en cache hors ligne. Les tâches longues (sorties, accords,
// correspondants, vœux) restent sur le web.

/** Une absence d'internat (annoncée, demandée, décidée…) vue par la famille. */
@Serializable
data class AbsenceInternat(
    val id: String,
    @SerialName("du_nuit") val duNuit: String,
    @SerialName("au_nuit") val auNuit: String,
    val mode: String = "annonce",
    val statut: String,
    val tardive: Boolean = false,
    @SerialName("motif_refus_texte") val motifRefusTexte: String? = null,
    val opposition: Boolean = false,
)

/** Corps de `POST /internat/absences` : annonce avant l'heure limite (jamais une régularisation depuis l'appli). */
@Serializable
data class AnnonceAbsenceInternat(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("du_nuit") val duNuit: String,
    @SerialName("au_nuit") val auNuit: String,
    val regularisation: Boolean = false,
)

/** Une ligne de l'attendu d'une nuit. `nom` et `prenom` absents pour un élève protégé caché au lecteur. */
@Serializable
data class LigneAttendu(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String? = null,
    val prenom: String? = null,
    val protege: Boolean = false,
    @SerialName("chambre_code") val chambreCode: String? = null,
    @SerialName("lit_numero") val litNumero: Int? = null,
    val statut: String,
    @SerialName("motif_code") val motifCode: String? = null,
)

@Serializable
data class AttenduNuit(
    val nuit: String,
    @SerialName("calcule_le") val calculeLe: String = "",
    val lignes: List<LigneAttendu> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). */
object Internat {
    const val PREFIXE_CHEMINS = "/internat/"

    const val MENTION_WEB =
        "Les sorties, les accords, les correspondants et les vœux de cohabitation se gèrent sur le web."

    /** Annonce en deux gestes : on choisit le départ et le nombre de nuits, puis on confirme. */
    val DEPARTS: List<Pair<Int, String>> = listOf(0 to "Cette nuit", 1 to "Demain soir", 2 to "Après-demain")
    val DUREES: List<Pair<Int, String>> = listOf(1 to "1 nuit", 2 to "2 nuits", 3 to "3 nuits")

    /** Première et dernière nuit : `aujourdhui` + `decalage` jours, sur `nuits` nuits (au moins une). */
    fun plageNuits(aujourdhui: LocalDate, decalage: Int, nuits: Int): Pair<String, String> {
        val du = aujourdhui.plusDays(decalage.toLong().coerceAtLeast(0))
        val au = du.plusDays((nuits.coerceAtLeast(1) - 1).toLong())
        return du.toString() to au.toString()
    }

    /** `2026-06-05` → `05/06/2026`. */
    fun date(iso: String): String {
        val d = iso.take(10).split('-')
        return if (d.size == 3) "${d[2]}/${d[1]}/${d[0]}" else iso
    }

    /** « La nuit du 05/06/2026 » ou « Du 05/06/2026 au 07/06/2026 ». */
    fun periode(du: String, au: String): String =
        if (du == au) "La nuit du ${date(du)}" else "Du ${date(du)} au ${date(au)}"

    fun libelleStatutAbsence(s: String) = when (s) {
        "demandee" -> "Demandée : en attente de la vie scolaire"
        "annoncee" -> "Annoncée"
        "acceptee" -> "Acceptée"
        "refusee" -> "Refusée"
        "bloquee" -> "Bloquée"
        "regularisee" -> "Régularisée"
        "annulee" -> "Annulée"
        else -> s
    }

    /** Lignes complémentaires : retard d'annonce, opposition (jamais l'identité), motif d'un refus. */
    fun complements(a: AbsenceInternat): List<String> = buildList {
        if (a.tardive) add("Annonce tardive : la vie scolaire décide.")
        if (a.opposition) add("Un titulaire s'oppose : à régler avec l'établissement.")
        a.motifRefusTexte?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Motif : $it") }
    }

    /** Une absence annulée ou refusée n'est plus active : on peut encore l'annuler seulement si elle l'est. */
    fun active(a: AbsenceInternat) = a.statut in setOf("demandee", "annoncee", "acceptee")

    /** Les plus récentes d'abord ; à égalité, par identifiant (ordre stable). */
    fun ordonner(l: List<AbsenceInternat>): List<AbsenceInternat> =
        l.sortedWith(compareByDescending<AbsenceInternat> { it.duNuit }.thenBy { it.id })

    fun nomEleve(l: LigneAttendu): String = when {
        l.protege -> "Élève protégé"
        else -> listOfNotNull(l.prenom, l.nom).joinToString(" ").ifBlank { "Élève" }
    }

    fun libelleStatutAttendu(s: String) = when (s) {
        "attendu" -> "Attendu"
        "ajoute" -> "Nuit exceptionnelle"
        "retire" -> "Retiré de l'attendu"
        "non_attendu" -> "Hors rythme"
        else -> s
    }

    /** Chambre et lit : « Chambre 12 · lit 2 » ; « Sans chambre » sinon. */
    fun emplacement(l: LigneAttendu): String {
        val c = l.chambreCode?.trim()?.takeIf { it.isNotEmpty() } ?: return "Sans chambre"
        return "Chambre $c" + (l.litNumero?.let { " · lit $it" } ?: "")
    }

    /** Par chambre puis lit puis nom (ordre stable). */
    fun ordonnerAttendu(l: List<LigneAttendu>): List<LigneAttendu> =
        l.sortedWith(
            compareBy<LigneAttendu> { it.chambreCode ?: "~" }
                .thenBy { it.litNumero ?: Int.MAX_VALUE }
                .thenBy { nomEleve(it) }
                .thenBy { it.eleveId },
        )

    /** « 18 attendus, 1 retiré » ; les lignes hors rythme ne comptent pas. */
    fun resume(l: List<LigneAttendu>): String {
        val attendus = l.count { it.statut == "attendu" || it.statut == "ajoute" }
        val retires = l.count { it.statut == "retire" }
        val base = if (attendus == 1) "1 élève attendu" else "$attendus élèves attendus"
        return if (retires > 0) "$base, $retires retiré" + (if (retires > 1) "s" else "") else base
    }
}

// ---------- Appels ----------

/** Un temps du soir prévu pour un interne (étude, activité). */
@Serializable
data class TempsInternat(
    val libelle: String,
    val lieu: String? = null,
    val debut: String,
    val fin: String,
)

@Serializable
data class PlanningInternat(@SerialName("etudes_et_activites") val temps: List<TempsInternat> = emptyList())

/** « mar. 7 déc. à 17 h 30 », à l'heure de Paris. */
fun libelleTemps(debut: String): String = runCatching {
    java.time.format.DateTimeFormatter.ofPattern("EEE d MMM 'à' HH'h'mm", java.util.Locale.FRANCE)
        .format(java.time.OffsetDateTime.parse(debut).atZoneSameInstant(java.time.ZoneId.of("Europe/Paris")))
}.getOrDefault(debut)

suspend fun ApiClient.planningInternat(eleveId: String): PlanningInternat =
    get("/internat/eleves/${ApiClient.seg(eleveId)}/planning", PlanningInternat.serializer())

/** `GET /internat/eleves/{id}/absences` : absences d'internat de l'enfant (lien parent-enfant jugé par le serveur). */
suspend fun ApiClient.absencesInternat(eleveId: String): List<AbsenceInternat> =
    get("/internat/eleves/${ApiClient.seg(eleveId)}/absences", ListSerializer(AbsenceInternat.serializer()))

/** `POST /internat/absences` : annonce une absence (clé d'idempotence rejouée par l'appelant en cas de doute). */
suspend fun ApiClient.annoncerAbsenceInternat(corps: AnnonceAbsenceInternat, cle: String? = null): AbsenceInternat =
    post(
        "/internat/absences",
        json.encodeToString(AnnonceAbsenceInternat.serializer(), corps),
        AbsenceInternat.serializer(),
        cle = cle,
    )

/** `GET /internat/nuits/{nuit}/attendu` : l'attendu d'une nuit pour le périmètre du surveillant. */
suspend fun ApiClient.attenduNuit(nuit: String): AttenduNuit =
    get("/internat/nuits/${ApiClient.seg(nuit)}/attendu", AttenduNuit.serializer())

/** Alerte envoyée à l'astreinte de nuit (INT-251) : `moi` = elle m'est adressée. */
@Serializable
data class AlerteNuit(
    @SerialName("source_id") val sourceId: String,
    val genre: String,
    val niveau: Int = 1,
    @SerialName("accusee_le") val accuseeLe: String? = null,
    val moi: Boolean = false,
)

fun alertesAAccuser(l: List<AlerteNuit>) = l.filter { it.moi && it.accuseeLe == null }

suspend fun ApiClient.alertesNuit(): List<AlerteNuit> =
    get("/internat/encadrement/astreinte/alertes", ListSerializer(AlerteNuit.serializer()))

suspend fun ApiClient.accuserAlerteNuit(sourceId: String, cle: String? = null) =
    envoyerSansReponse("POST", "/internat/encadrement/astreinte/alertes/${ApiClient.seg(sourceId)}/accuser", "{}", cle = cle)

// ---------- Modules (registre) ----------

/** Internat de mon enfant (socle 41) : annoncer une absence, suivre les demandes. Famille. */
val MODULE_INTERNAT_FAMILLE = Module("INTERNAT_FAMILLE", "Internat de mon enfant", 208, "calendrier")

val DECLARATION_INTERNAT_FAMILLE = declarer(MODULE_INTERNAT_FAMILLE) { it.profil == Profil.FAMILLE }

/** Nuit à l'internat (socle 41) : qui est attendu, où. Personnel de l'internat. */
val MODULE_INTERNAT_NUIT = Module("INTERNAT_NUIT", "Internat : la nuit", 209, "liste")

val DECLARATION_INTERNAT_NUIT = declarer(MODULE_INTERNAT_NUIT) { it.profil == Profil.PERSONNEL && it.a("internat.lire") }
