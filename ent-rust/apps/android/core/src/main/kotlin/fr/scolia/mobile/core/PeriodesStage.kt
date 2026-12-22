package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Stages (socle 39, ST1) : périodes de stage de l'établissement, en lecture ----------
// Sources : `ent-api/src/stages.rs` (`GET /stages/periodes`). Version « quotidienne » : un membre du personnel qui a `stages.lire`
// voit les périodes (dates, public, état) pour répondre à une famille ou à un élève. Le serveur ne sert pas encore de convention
// ni de suivi par élève : tout le reste (création des périodes, carnet d'organismes, assurance) reste sur le web. Lecture directe.

@Serializable
data class PublicPeriodeStage(
    @SerialName("classe_id") val classeId: String? = null,
    @SerialName("groupe_id") val groupeId: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
)

@Serializable
data class PeriodeStage(
    val id: String,
    @SerialName("dispositif_code") val dispositifCode: String = "",
    val libelle: String,
    val du: String,
    val au: String,
    /** `collective` ou `individuelle`. */
    val type: String = "collective",
    val motif: String? = null,
    /** `brouillon`, `publiee` ou `fermee`. */
    val etat: String,
    val publics: List<PublicPeriodeStage> = emptyList(),
)

object PeriodesStage {
    val MODULE = Module("STAGES", "Stages", 167, "valise")

    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        // Le serveur exige la portée établissement : un professeur (« mes_classes ») recevrait un 403.
        c.profil == Profil.PERSONNEL && c.aEtablissement("stages.lire")
    }

    fun libelleEtat(e: String) = when (e) {
        "brouillon" -> "En préparation"
        "publiee" -> "Publiée"
        "fermee" -> "Fermée"
        else -> e
    }

    fun titre(p: PeriodeStage) = p.libelle

    fun detail(p: PeriodeStage): String = buildString {
        append("Du ${Demandes.date(p.du)} au ${Demandes.date(p.au)}")
        append(" · ").append(if (p.type == "individuelle") "individuelle" else "collective")
        append(" · ").append(libelleEtat(p.etat))
        if (p.publics.isNotEmpty()) append(" · ").append(resumePublics(p.publics))
    }

    fun resumePublics(l: List<PublicPeriodeStage>): String {
        val c = l.count { it.classeId != null }
        val g = l.count { it.groupeId != null }
        val e = l.count { it.eleveId != null }
        return listOfNotNull(
            if (c > 0) "$c classe(s)" else null,
            if (g > 0) "$g groupe(s)" else null,
            if (e > 0) "$e élève(s)" else null,
        ).joinToString(", ")
    }

    /** Les périodes en cours ou à venir d'abord (publiées, par date de début), les fermées et brouillons ensuite. */
    fun ordonner(l: List<PeriodeStage>): List<PeriodeStage> =
        l.sortedWith(compareBy({ rang(it.etat) }, { it.du }))

    private fun rang(e: String) = when (e) { "publiee" -> 0; "brouillon" -> 1; else -> 2 }

    const val AUCUNE = "Aucune période de stage."
}

suspend fun ApiClient.periodesStage(): List<PeriodeStage> = get("/stages/periodes", ListSerializer(PeriodeStage.serializer()))
