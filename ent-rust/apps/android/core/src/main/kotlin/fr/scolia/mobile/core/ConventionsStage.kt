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
)

@Serializable
data class EnvoisConvention(
    val envoyes: Int = 0,
    @SerialName("sans_adresse") val sansAdresse: List<String> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ConventionsStage {
    val MODULE = Module("CONVENTIONS_STAGE", "Conventions de stage", 176, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }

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
        if (estEleve) add("protege" to "Discrimination ou violence sexiste ou sexuelle")
    }

    const val URGENCE = "En cas de danger immédiat, appelez le 17 ou le 112."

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
