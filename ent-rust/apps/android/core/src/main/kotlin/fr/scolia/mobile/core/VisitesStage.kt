package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Mes stagiaires (socle 39, lot ST4) : le référent voit ses visites et saisit un compte rendu ----------
// Sources : `ent-types` (`StageSuiviDto`, `stages_visites.rs`) et `ent-api` (`/stages/suivis`, `/stages/visites`).
// Planification détaillée, historique et évaluation de l'accueil : web. Rien n'est gardé hors ligne.

@Serializable
data class Stagiaire(
    @SerialName("stage_id") val stageId: String,
    val eleve: String,
    val organisme: String = "",
    val du: String? = null,
    val au: String? = null,
)

@Serializable
data class VisiteAFaire(
    @SerialName("stage_id") val stageId: String,
    /** Absent : contact exigé que personne n'a encore prévu. */
    @SerialName("visite_id") val visiteId: String? = null,
    val eleve: String,
    val organisme: String = "",
    @SerialName("code_postal") val codePostal: String? = null,
    val commune: String? = null,
    @SerialName("type_visite") val typeVisite: String,
    val modalite: String,
    @SerialName("prevue_le") val prevueLe: String? = null,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object VisitesStage {
    val MODULE = Module("MES_STAGIAIRES", "Mes stagiaires", 216, "liste")

    /** Le référent est un professeur : il ne tient souvent aucun droit d'établissement sur les stages. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("appel.faire") || c.aEtablissement("stages.preparer"))
    }

    fun libelle(type: String): String = when (type) {
        "debut" -> "Prise de contact au début"
        "suivi" -> "Suivi"
        "rencontre" -> "Rencontre avec l'élève et le tuteur"
        "evaluation" -> "Bilan d'évaluation"
        "supplementaire" -> "Visite supplémentaire"
        else -> "Visite"
    }

    fun detail(v: VisiteAFaire): String {
        val moyen = when (v.modalite) {
            "telephone" -> "par téléphone"
            "visio" -> "en visio"
            else -> "sur place"
        }
        val quand = v.prevueLe?.let { "prévue le ${MesMissions.jour(it)}" } ?: "à prévoir"
        val retard = if (v.enRetard) " · en retard" else ""
        return "${libelle(v.typeVisite)}, $moyen, $quand$retard"
    }

    fun chemin(stageId: String) = "/stages/dossiers/${ApiClient.seg(stageId)}/visites"
}

suspend fun ApiClient.mesStagiaires(): List<Stagiaire> = get("/stages/suivis", ListSerializer(Stagiaire.serializer()))

suspend fun ApiClient.visitesAFaire(): List<VisiteAFaire> = get("/stages/visites", ListSerializer(VisiteAFaire.serializer()))

suspend fun ApiClient.prevoirVisite(stageId: String, type: String, jour: String, cle: String? = null) {
    val corps = buildJsonObject {
        put("type_visite", type)
        put("modalite", "sur_place")
        put("prevue_le", jour)
    }.toString()
    postSansReponse(VisitesStage.chemin(stageId), corps, cle = cle)
}

/** Le serveur accepte le même compte rendu renvoyé deux fois (réseau coupé). */
suspend fun ApiClient.compteRenduVisite(
    stageId: String,
    visiteId: String,
    texte: String,
    present: Boolean?,
    securite: Boolean?,
    cle: String? = null,
) {
    val corps = buildJsonObject {
        put("compte_rendu", texte)
        present?.let { put("presence_constatee", it) }
        securite?.let { put("securite_ok", it) }
    }.toString()
    postSansReponse("${VisitesStage.chemin(stageId)}/${ApiClient.seg(visiteId)}/compte-rendu", corps, cle = cle)
}
