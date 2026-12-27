package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Conventions de stage (socle 39, lot ST1 c) : élève et responsables ----------
// Sources : `ent-types/src/stages.rs` (`MaConventionDto`, `EnvoisConventionDto`) et `ent-api` (`/stages/mes-conventions`).
// La signature elle-même se fait par le lien personnel reçu par courriel (page web) ; la validation et le suivi par
// l'établissement restent sur le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class MaConvention(
    @SerialName("stage_id") val stageId: String,
    val eleve: String,
    val organisme: String,
    val du: String,
    val au: String,
    /** `a_signer`, `signee`. */
    val etat: String,
    /** Vrai si la signature de ce compte est encore attendue. */
    @SerialName("a_signer") val aSigner: Boolean = false,
    /** Numéros d'urgence choisis par l'établissement, montrés avec « J'ai un problème ». */
    @SerialName("message_urgence") val messageUrgence: String = "",
)

@Serializable
data class EnvoisConvention(
    val envoyes: Int = 0,
    @SerialName("sans_adresse") val sansAdresse: List<String> = emptyList(),
)

/** Un stage de l'élève (`MonAttestationDto`, `ent-types/src/stages_attestation.rs`) : seul ce qui sert à l'évaluation de l'accueil. */
@Serializable
data class StageAEvaluer(
    @SerialName("stage_id") val stageId: String,
    val organisme: String,
    @SerialName("peut_evaluer_accueil") val peutEvaluer: Boolean = false,
)

/** Une période dans le suivi de l'allocation (`MaPeriodeAllocationDto`, `ent-types/src/stages_allocation.rs`). */
@Serializable
data class MaPeriodeAllocation(
    @SerialName("stage_id") val stageId: String,
    val eleve: String,
    val organisme: String,
    val du: String? = null,
    val au: String? = null,
    val etat: String,
    @SerialName("jours_payes") val joursPayes: Int? = null,
    @SerialName("montant_centimes") val montantCentimes: Long? = null,
)

@Serializable
data class MesAllocations(val periodes: List<MaPeriodeAllocation> = emptyList())

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ConventionsStage {
    val MODULE = Module("CONVENTIONS_STAGE", "Conventions de stage", 176, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }

    fun etatAllocation(etat: String): String = when (etat) {
        "calculee" -> "Calculée, à contrôler"
        "controlee" -> "Contrôlée"
        "reportee_aplypro" -> "Transmise au paiement"
        "versement_constate" -> "Versement constaté"
        else -> "À calculer"
    }

    fun detailAllocation(p: MaPeriodeAllocation): String {
        val montant = p.montantCentimes?.let { " · ${p.joursPayes ?: 0} jours, ${Recus.euros(it)}" } ?: ""
        return "${p.organisme} · ${etatAllocation(p.etat)}$montant"
    }

    fun chemin(stageId: String, fin: String) = "/stages/mes-conventions/${ApiClient.seg(stageId)}/$fin"

    fun etat(c: MaConvention): String = when {
        c.aSigner -> "À signer"
        c.etat == "signee" -> "Signée"
        else -> "Signatures en cours"
    }

    fun detail(c: MaConvention): String = "${c.organisme} · du ${MesMissions.jour(c.du)} au ${MesMissions.jour(c.au)} · ${etat(c)}"

    /** `aide` pour tous, `protege` pour l'élève seul : le serveur le refuse à un responsable. */
    fun motifsAlerte(estEleve: Boolean): List<Pair<String, String>> = buildList {
        add("aide" to "J'ai besoin d'aide sur mon stage")
        if (estEleve) add("protege" to "Violence, harcèlement, discrimination ou danger dans l'organisme")
    }

    /** L124-4 : quatre questions notées de 1 à 4, dans l'ordre attendu par le serveur. */
    val QUESTIONS_ACCUEIL: List<Pair<String, String>> = listOf(
        "accueil" to "J'ai été bien accueilli",
        "encadrement" to "J'ai été encadré et accompagné",
        "activites" to "Les activités correspondaient à ce qui était prévu",
        "securite" to "Je me suis senti en sécurité",
    )

    val REPONSES_ACCUEIL: List<String> = listOf("Pas du tout", "Plutôt non", "Plutôt oui", "Tout à fait")

    fun avisComplet(notes: Map<String, Int>): Boolean = QUESTIONS_ACCUEIL.all { notes[it.first] in 1..4 }

    const val AVIS_ACCUEIL = "Sans effet sur votre évaluation. L'organisme ne voit pas vos réponses."

    const val URGENCE = "En cas de danger immédiat, appelez le 17 ou le 112."

    /** La phrase du serveur, ou les numéros de base si elle manque. */
    fun urgence(c: MaConvention): String = c.messageUrgence.ifEmpty { URGENCE }

    fun messageParti(type: String): String =
        if (type == "protege") "Votre message est parti. L'organisme ne reçoit plus rien de notre part pour ce stage."
        else "Votre message est parti."

    fun compteRendu(e: EnvoisConvention): String =
        if (e.envoyes > 0) "Votre lien de signature est parti par courriel."
        else "Aucun courriel n'est connu pour vous : signez sur papier auprès de l'établissement."
}

suspend fun ApiClient.mesConventionsStage(): List<MaConvention> =
    get("/stages/mes-conventions", ListSerializer(MaConvention.serializer()))

suspend fun ApiClient.monLienConvention(stageId: String, cle: String? = null): EnvoisConvention =
    post(ConventionsStage.chemin(stageId, "lien"), "{}", EnvoisConvention.serializer(), cle = cle)

suspend fun ApiClient.conventionStagePdf(stageId: String): ByteArray = getOctets(ConventionsStage.chemin(stageId, "pdf"))

suspend fun ApiClient.alerterStage(stageId: String, type: String, motif: String) {
    val corps = buildJsonObject {
        put("type_signalement", type)
        put("motif", motif)
    }.toString()
    postSansReponse(ConventionsStage.chemin(stageId, "alerte"), corps)
}

suspend fun ApiClient.mesAllocationsStage(): MesAllocations =
    get("/stages/mes-allocations", MesAllocations.serializer())

suspend fun ApiClient.stagesAEvaluer(): List<StageAEvaluer> =
    get("/stages/mes-attestations", ListSerializer(StageAEvaluer.serializer())).filter { it.peutEvaluer }

suspend fun ApiClient.evaluerAccueilStage(stageId: String, notes: Map<String, Int>, recommande: Boolean, commentaire: String) {
    val corps = buildJsonObject {
        notes.forEach { (question, note) -> put(question, note) }
        put("recommande", recommande)
        put("commentaire", commentaire)
    }.toString()
    postSansReponse("/stages/mes-attestations/${ApiClient.seg(stageId)}/accueil", corps)
}
