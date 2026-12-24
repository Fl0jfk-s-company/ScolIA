package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Mes missions et mes pouvoirs de signature (personnels, socle 6, lots P4 et P6) ----------
// Sources : `ent-types/src/personnels_missions.rs` (`MissionDto`, `PerimetreMissionDto`), `personnels_delegations.rs`
// (`HabilitationDto`) et `ent-api` (`/personnels/moi/missions`, `/personnels/moi/signature`). Lecture seule, **sur soi-même
// uniquement** : le serveur ne rend que les missions et pouvoirs de l'agent connecté. Nommer une mission, déléguer, organiser un
// intérim et révoquer restent sur le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class PerimetreMission(
    val nature: String,
    @SerialName("discipline_code") val disciplineCode: String? = null,
)

@Serializable
data class MissionMoi(
    val id: String,
    @SerialName("type_code") val typeCode: String = "",
    @SerialName("type_libelle") val typeLibelle: String,
    val du: String,
    val au: String? = null,
    val origine: String = "",
    val perimetres: List<PerimetreMission> = emptyList(),
    val annulee: Boolean = false,
    /** Active au jour de l'établissement. */
    val active: Boolean = false,
    @SerialName("droits_appliques") val droitsAppliques: Boolean = false,
)

@Serializable
data class PouvoirSignature(
    val id: String,
    /** Natures de documents ; `*` = toutes (intérim de direction). */
    val documents: List<String> = emptyList(),
    val du: String,
    val au: String? = null,
    /** `habilitation`, `delegation`, `interim`. */
    val origine: String = "",
    val formule: String? = null,
    val revoquee: Boolean = false,
    val active: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object MesMissions {
    const val PREFIXE_CHEMINS = "/personnels/moi/"

    val MODULE = Module("MES_MISSIONS", "Missions et signatures", 332, "personne")

    /**
     * Le personnel qui enseigne (professeur principal, référent…) ou qui a un droit à l'échelle de l'établissement (direction,
     * secrétariat : pouvoirs de signature). Un compte sans aucun droit n'a que le socle. Le serveur ne rend de toute façon que
     * ce qui concerne l'agent connecté (404 ou liste vide sinon).
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.enseigne || c.droits.any { it.portee == ContexteModule.PORTEE_ETABLISSEMENT })
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    /** « depuis le 01/09/2026 » ou « du 01/09/2026 au 04/07/2027 ». */
    fun periode(du: String, au: String?): String = if (au == null) "depuis le ${jour(du)}" else "du ${jour(du)} au ${jour(au)}"

    fun libellePerimetre(p: PerimetreMission): String {
        val base = when (p.nature) {
            "groupe" -> "Groupe"
            "classe" -> "Classe"
            "eleves" -> "Élèves"
            "agents" -> "Agents"
            "discipline" -> "Discipline"
            "etablissement" -> "Établissement"
            else -> p.nature.replace('_', ' ').replaceFirstChar { it.uppercase() }
        }
        return p.disciplineCode?.takeIf { it.isNotBlank() }?.let { "$base ($it)" } ?: base
    }

    fun ligneMission(m: MissionMoi): String {
        val perim = m.perimetres.map(::libellePerimetre).distinct().joinToString(", ")
        return listOf(periode(m.du, m.au), perim).filter { it.isNotBlank() }.joinToString(" · ")
    }

    fun etatMission(m: MissionMoi): String = when {
        m.annulee -> "Annulée"
        m.active -> "En cours"
        else -> "Terminée ou à venir"
    }

    /** Missions à montrer : les actives d'abord, puis les autres, chacune de la plus récente à la plus ancienne. */
    fun triMissions(l: List<MissionMoi>): List<MissionMoi> =
        l.filter { !it.annulee }.sortedWith(compareByDescending<MissionMoi> { it.active }.thenByDescending { it.du })

    fun origineSignature(o: String): String = when (o) {
        "habilitation" -> "Habilitation"
        "delegation" -> "Délégation"
        "interim" -> "Intérim"
        else -> o.replace('_', ' ').replaceFirstChar { it.uppercase() }
    }

    fun documents(p: PouvoirSignature): String = when {
        p.documents.isEmpty() -> "Aucun document"
        p.documents.contains("*") -> "Tous les documents"
        else -> p.documents.joinToString(", ") { it.replace('_', ' ') }
    }

    fun etatPouvoir(p: PouvoirSignature): String = when {
        p.revoquee -> "Révoqué"
        p.active -> "Valide aujourd'hui"
        else -> "Non valide aujourd'hui"
    }

    /** Pouvoirs à montrer : les valides d'abord, puis les autres, les plus récents en premier. */
    fun triPouvoirs(l: List<PouvoirSignature>): List<PouvoirSignature> =
        l.sortedWith(compareByDescending<PouvoirSignature> { it.active && !it.revoquee }.thenByDescending { it.du })
}

// ---------- Appels ----------

suspend fun ApiClient.mesMissions(): List<MissionMoi> =
    get("/personnels/moi/missions", ListSerializer(MissionMoi.serializer()))

suspend fun ApiClient.mesPouvoirsSignature(): List<PouvoirSignature> =
    get("/personnels/moi/signature", ListSerializer(PouvoirSignature.serializer()))
