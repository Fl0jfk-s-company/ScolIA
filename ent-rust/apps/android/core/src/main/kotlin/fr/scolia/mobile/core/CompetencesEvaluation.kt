package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Compétences d'une évaluation (socle 22, lot C2) : positionner les élèves sur les éléments choisis. Le choix des éléments
// reste sur le web. Sources : `ent-types/src/competences_suivi.rs`. Aucun cache hors ligne (préfixe `/competences/`).

@Serializable
data class ElementGrille(val id: String, val code: String, val libelle: String)

@Serializable
data class CaseCompetence(
    @SerialName("element_id") val elementId: String,
    @SerialName("echelle_code") val echelleCode: String,
    val statut: String? = null,
    @SerialName("niveau_code") val niveauCode: String? = null,
)

@Serializable
data class LigneCompetences(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    /** `absent`, `a_rattraper`, `dispense` ou `non_rendu` à l'évaluation : on ne positionne pas. */
    val empeche: String? = null,
    @SerialName("saisie_ouverte") val saisieOuverte: Boolean = false,
    val cases: List<CaseCompetence> = emptyList(),
)

@Serializable
data class GrilleCompetences(
    @SerialName("evaluation_id") val evaluationId: String,
    val titre: String,
    val date: String,
    @SerialName("peut_saisir") val peutSaisir: Boolean = false,
    val elements: List<ElementGrille> = emptyList(),
    val eleves: List<LigneCompetences> = emptyList(),
)

@Serializable
data class SaisieCaseCompetence(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("element_id") val elementId: String,
    val statut: String? = null,
    val niveau: String? = null,
    val motif: String? = null,
)

@Serializable
data class SaisirColonnesBody(val saisies: List<SaisieCaseCompetence>)

/** Valeur d'une case : `""` vide, `n:<niveau>` positionné, `ne` non évalué, `nv:<motif>` non évaluable, `nv` non évaluable déjà enregistré. */
object CompetencesEvaluation {
    fun valeur(c: CaseCompetence): String = when {
        c.statut == "positionne" && c.niveauCode != null -> "n:${c.niveauCode}"
        c.statut == "non_evalue" -> "ne"
        // Le motif interne n'est pas rendu par la grille : on n'en affiche donc aucun.
        c.statut == "non_evaluable" -> "nv"
        else -> ""
    }

    fun libelleEmpeche(m: String): String = when (m) {
        "absent" -> "Absent"
        "a_rattraper" -> "À rattraper"
        "non_rendu" -> "Non rendu"
        else -> "Dispensé"
    }

    /** `actuelle` : valeur enregistrée ; un « non évaluable » enregistré s'affiche sans motif. */
    fun options(echelle: EchelleCompetence?, actuelle: String = ""): List<Pair<String, String>> =
        listOf("" to "—") +
            (echelle?.niveaux.orEmpty().sortedBy { it.rang }.map { "n:${it.code}" to it.libelle }) +
            listOf("ne" to "Non évalué") +
            (if (actuelle == "nv") listOf("nv" to "Non évaluable") else emptyList()) +
            CompetencesPersonnel.MOTIFS_NON_EVALUABLE.map { "nv:$it" to "Non évaluable : ${CompetencesPersonnel.libelleMotifNonEvaluable(it)}" }

    private fun saisie(eleveId: String, elementId: String, v: String): SaisieCaseCompetence = when {
        v.startsWith("n:") -> SaisieCaseCompetence(eleveId, elementId, "positionne", v.removePrefix("n:"))
        v.startsWith("nv:") -> SaisieCaseCompetence(eleveId, elementId, "non_evaluable", motif = v.removePrefix("nv:"))
        v == "ne" -> SaisieCaseCompetence(eleveId, elementId, "non_evalue")
        else -> SaisieCaseCompetence(eleveId, elementId)
    }

    /** Seules les cases modifiées partent ; la clé de `saisi` est « élève|élément ». */
    fun modifications(g: GrilleCompetences, saisi: Map<String, String>): List<SaisieCaseCompetence> =
        g.eleves.flatMap { l ->
            l.cases.mapNotNull { c ->
                val nouveau = saisi["${l.eleveId}|${c.elementId}"]
                if (nouveau == null || nouveau == valeur(c)) null else saisie(l.eleveId, c.elementId, nouveau)
            }
        }
}

suspend fun ApiClient.competencesEvaluation(evaluationId: String): GrilleCompetences =
    get("/competences/evaluations/${ApiClient.seg(evaluationId)}", GrilleCompetences.serializer())

suspend fun ApiClient.saisirCompetencesEvaluation(evaluationId: String, corps: SaisirColonnesBody): GrilleCompetences =
    post("/competences/evaluations/${ApiClient.seg(evaluationId)}/positionnements", json.encodeToString(SaisirColonnesBody.serializer(), corps), GrilleCompetences.serializer())
