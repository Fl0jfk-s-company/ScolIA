package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Discipline (socle 13, lot D11) : file de traitement de la vie scolaire (DIS-128) ----------
// Sources : `ent-api/src/discipline.rs` (`file`, `prendre_en_charge`). Incidents ouverts, gravité immédiate d'abord puis du plus
// ancien au plus récent (ordre du serveur, conservé). Aucun nom d'élève ni texte de faits dans la file : seulement le numéro,
// le lieu, la gravité, des compteurs. Le détail et les suites restent sur le web (D-003). Lecture directe.

@Serializable
data class LigneFile(
    val id: String,
    val numero: String,
    @SerialName("survenu_le") val survenuLe: String,
    @SerialName("lieu_type") val lieuType: String,
    val gravite: String,
    /** `declare` ou `pris_en_charge`. */
    val etat: String,
    @SerialName("fait_constate") val faitConstate: Boolean = false,
    @SerialName("pris_en_charge_par") val prisEnChargePar: String? = null,
    val eleves: Long = 0,
    @SerialName("eleves_sans_suite") val elevesSansSuite: Long = 0,
    @SerialName("rapports_attendus") val rapportsAttendus: Long = 0,
    @SerialName("engagement_obligatoire") val engagementObligatoire: Boolean = false,
)

object FileDiscipline {
    val MODULE = Module("FILE_DISCIPLINE", "File discipline", 129, "valide")

    /** Vie scolaire et direction : `discipline.incidents.traiter`. */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c -> c.profil == Profil.PERSONNEL && c.a("discipline.incidents.traiter") }

    fun libelleLieu(l: String) = when (l) {
        "salle" -> "Salle de cours"
        "cour" -> "Cour"
        "couloir" -> "Couloir"
        "cantine" -> "Restauration"
        "internat" -> "Internat"
        "sortie" -> "Sortie ou voyage"
        "transport" -> "Transport"
        "abords" -> "Abords de l'établissement"
        "en_ligne" -> "En ligne"
        "stage" -> "Stage"
        "autre" -> "Autre lieu"
        else -> l
    }

    fun libelleGravite(g: String) = when (g) {
        "ordinaire" -> "Ordinaire"
        "importante" -> "Importante"
        "immediate" -> "Immédiate (à signaler à la direction)"
        else -> g
    }

    fun heure(iso: String, fuseau: java.time.ZoneId = java.time.ZoneId.systemDefault()): String =
        try {
            java.time.OffsetDateTime.parse(iso).atZoneSameInstant(fuseau).let { "%02d/%02d à %02d:%02d".format(it.dayOfMonth, it.monthValue, it.hour, it.minute) }
        } catch (e: Exception) {
            iso
        }

    fun titre(l: LigneFile) = "${l.numero} · ${libelleGravite(l.gravite)}"

    fun detail(l: LigneFile): String = buildString {
        append(libelleLieu(l.lieuType)).append(" · ").append(heure(l.survenuLe))
        append(" · ").append(l.eleves).append(" élève(s)")
        if (l.elevesSansSuite > 0) append(" · ").append(l.elevesSansSuite).append(" sans suite")
        if (l.rapportsAttendus > 0) append(" · ").append(l.rapportsAttendus).append(" rapport(s) attendu(s)")
        if (l.engagementObligatoire) append(" · engagement de procédure obligatoire")
        append(if (l.prisEnChargePar == null) " · à prendre en charge" else " · pris en charge")
    }

    fun prenable(l: LigneFile) = l.prisEnChargePar == null && l.etat == "declare"

    fun urgentes(l: List<LigneFile>) = l.count { it.gravite == "immediate" && it.prisEnChargePar == null }

    fun resume(l: List<LigneFile>): String = when {
        l.isEmpty() -> "Aucun incident à traiter."
        urgentes(l) > 0 -> "${l.size} incident(s) ouvert(s), dont ${urgentes(l)} de gravité immédiate à prendre en charge."
        else -> "${l.size} incident(s) ouvert(s)."
    }

    fun question(l: LigneFile) = "Prendre en charge l'incident ${l.numero} ?"
    const val MESSAGE_COUPURE = "La connexion a échoué : la prise en charge n'est peut-être pas enregistrée. Actualisez la file avant de recommencer."
    fun intention(id: String) = "incident-prise:$id"
}

suspend fun ApiClient.fileDiscipline(): List<LigneFile> =
    get("/discipline/file", ListSerializer(LigneFile.serializer()))

suspend fun ApiClient.prendreEnChargeIncident(id: String, cle: String? = null) {
    postSansReponse("/discipline/incidents/${ApiClient.seg(id)}/prise-en-charge", "{}", cle)
}

// ---------- Alertes de vigilance (lot D10, DIS-238) : vie scolaire sur mobile ----------
// Sources : `ent-api/src/discipline_d10.rs` (`alertes`, `prendre_en_charge`, `clore`). Une alerte n'est jamais montrée à la
// famille ; le nom n'est donné par le serveur qu'à qui voit l'élève.

@Serializable
data class AlerteVigilance(
    val id: String,
    val regle: String = "",
    val raisons: String = "",
    /** `ouverte`, `prise_en_charge` ou `close` (liste ouverte). */
    val etat: String,
    @SerialName("pris_en_charge_par") val prisEnChargePar: String? = null,
    @SerialName("eleve_nom") val eleveNom: String? = null,
    @SerialName("eleve_classe") val eleveClasse: String? = null,
)

object Vigilance {
    /** Liste fermée des suites d'une clôture (serveur : `ClotureAlerte`). */
    val SUITES: List<Pair<String, String>> = listOf(
        "entretien_eleve" to "Entretien avec l'élève",
        "contact_famille" to "Contact avec la famille",
        "suivi_educatif" to "Suivi éducatif ouvert ou en cours",
        "mesure_educative" to "Mesure éducative",
        "deja_connu" to "Situation déjà connue et suivie",
        "sans_suite" to "Sans suite",
    )

    fun titre(a: AlerteVigilance): String {
        val nom = a.eleveNom ?: "Un élève"
        return a.eleveClasse?.let { "$nom ($it)" } ?: nom
    }

    fun detail(a: AlerteVigilance): String =
        listOf(a.regle, a.raisons, if (a.prisEnChargePar == null) "à prendre en charge" else "prise en charge")
            .filter { it.isNotBlank() }.joinToString(" · ")

    fun prenable(a: AlerteVigilance) = a.prisEnChargePar == null && a.etat != "close"

    fun resume(l: List<AlerteVigilance>) = when {
        l.isEmpty() -> "Aucune alerte de vigilance."
        else -> "${l.size} alerte(s) de vigilance, dont ${l.count(::prenable)} à prendre en charge."
    }

    fun intentionPrise(id: String) = "vigilance-prise:$id"
    fun intentionCloture(id: String) = "vigilance-cloture:$id"
}

/** Les alertes ouvertes ; un compte sans ce droit n'a simplement pas de section. */
suspend fun ApiClient.alertesVigilance(): List<AlerteVigilance> =
    try {
        get("/discipline/alertes", ListSerializer(AlerteVigilance.serializer()))
    } catch (x: ErreurApi.Interdit) {
        emptyList()
    }

suspend fun ApiClient.prendreEnChargeAlerte(id: String, cle: String? = null) {
    postSansReponse("/discipline/alertes/${ApiClient.seg(id)}/prise-en-charge", "{}", cle)
}

suspend fun ApiClient.cloreAlerte(id: String, suite: String, cle: String? = null) {
    require(Vigilance.SUITES.any { it.first == suite })
    postSansReponse("/discipline/alertes/${ApiClient.seg(id)}/cloture", "{\"cloture\":\"$suite\"}", cle)
}
