package fr.scolia.mobile.core

import kotlinx.serialization.json.put
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Fiches de dialogue d'orientation (socle 23) : famille et élève ----------
// Sources : `ent-api/src/orientation_fiches.rs` (`/orientation/dialogue/…`). Le serveur juge tout et dit, fiche par fiche,
// ce que la personne peut faire (`actions`) : l'écran ne fait qu'afficher ces boutons.

@Serializable
data class MaFicheDialogue(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_prenom") val elevePrenom: String,
    val campagne: String,
    val statut: String,
    @SerialName("prochaine_action") val prochaineAction: String,
    @SerialName("a_faire") val aFaire: Boolean = false,
)

@Serializable
data class DestinationDialogue(val id: String, val libelle: String)

@Serializable
data class ChoixDialogue(val id: String, val libelle: String)

@Serializable
data class QuestionDialogue(
    val id: String,
    @SerialName("destination_id") val destinationId: String? = null,
    val nature: String,
    val libelle: String,
    @SerialName("min_choix") val minChoix: Int = 0,
    @SerialName("max_choix") val maxChoix: Int = 1,
    val choix: List<ChoixDialogue> = emptyList(),
)

@Serializable
data class VoeuDialogue(
    val rang: Int,
    @SerialName("destination_id") val destinationId: String,
    val destination: String,
    @SerialName("etablissement_souhaite") val etablissementSouhaite: String? = null,
    val reponses: List<String> = emptyList(),
)

@Serializable
data class DepotDialogue(
    val id: String,
    val etape: String,
    val signataire: String,
    @SerialName("depose_le") val deposeLe: String,
    val commentaire: String? = null,
    val voeux: List<VoeuDialogue> = emptyList(),
    @SerialName("etat_accord") val etatAccord: String = "",
)

@Serializable
data class AvisDialogue(
    val moment: String,
    val destination: String,
    val avis: String,
    val options: String? = null,
    val motif: String? = null,
)

@Serializable
data class DecisionDialogue(
    val destination: String,
    val motivation: String? = null,
    @SerialName("limite_reponse") val limiteReponse: String,
    val reponse: String? = null,
)

@Serializable
data class AppelDialogue(
    val etat: String,
    @SerialName("motif_famille") val motifFamille: String,
    val commission: String? = null,
    @SerialName("commission_le") val commissionLe: String? = null,
    val issue: String? = null,
    val destination: String? = null,
    val observations: String? = null,
)

@Serializable
data class ActionsFicheDialogue(
    val deposer: String? = null,
    val confirmer: Boolean = false,
    @SerialName("avis_eleve") val avisEleve: Boolean = false,
    @SerialName("repondre_decision") val repondreDecision: Boolean = false,
    @SerialName("retirer_appel") val retirerAppel: Boolean = false,
    /** Accepter, contester ou retirer demande une nouvelle identification par passkey. */
    @SerialName("preuve_passkey") val preuvePasskey: Boolean = false,
)

@Serializable
data class FicheDialogue(
    val id: String,
    val campagne: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val statut: String,
    @SerialName("prochaine_action") val prochaineAction: String,
    val destinations: List<DestinationDialogue> = emptyList(),
    val questions: List<QuestionDialogue> = emptyList(),
    val depots: List<DepotDialogue> = emptyList(),
    val avis: List<AvisDialogue> = emptyList(),
    @SerialName("avis_eleve") val avisEleve: String? = null,
    val decision: DecisionDialogue? = null,
    val appel: AppelDialogue? = null,
    @SerialName("procedure_appel") val procedureAppel: String = "",
    val actions: ActionsFicheDialogue = ActionsFicheDialogue(),
)

@Serializable
data class ReponseQuestionDialogueBody(
    @SerialName("question_id") val questionId: String,
    val choix: List<String> = emptyList(),
    val texte: String? = null,
)

@Serializable
data class VoeuDialogueBody(
    @SerialName("destination_id") val destinationId: String,
    @SerialName("etablissement_souhaite") val etablissementSouhaite: String? = null,
    val reponses: List<ReponseQuestionDialogueBody> = emptyList(),
)

@Serializable
data class DepotDialogueBody(
    val etape: String,
    val voeux: List<VoeuDialogueBody>,
    val commentaire: String? = null,
    val signature: String,
)

@Serializable
data class AccordDialogueBody(val accord: Boolean, val motif: String? = null)

@Serializable
data class AvisEleveDialogueBody(val texte: String)

@Serializable
data class ReponseDecisionDialogueBody(val accepte: Boolean, val motif: String? = null, val preuve: PreuveDialogue? = null)

@Serializable
data class RetraitDialogueBody(val preuve: PreuveDialogue? = null)

@Serializable
data class DefiDialogue(@SerialName("defi_id") val defiId: String, val options: JsonObject)

@Serializable
data class PreuveDialogue(@SerialName("defi_id") val defiId: String, val credential: JsonObject)

/** Libellés et contrôles de saisie (identiques au web, `modules/fiches_dialogue/modele.rs`). */
object FichesDialogue {
    const val VOEUX_MAX = 3

    fun statut(code: String): String = when (code) {
        "attente_famille" -> "Attente de la famille"
        "attente_second" -> "Attente du second responsable"
        "conflit" -> "Désaccord entre responsables"
        "attente_conseil" -> "Attente du conseil de classe"
        "attente_decision" -> "Attente de la décision"
        "attente_reponse" -> "Attente de la réponse à la décision"
        "a_notifier" -> "Décision à notifier"
        "delai_passe" -> "Délai passé, à constater"
        "refusee" -> "Décision refusée"
        "appel" -> "Appel en cours"
        "definitive" -> "Orientation définitive"
        "retiree" -> "Fiche retirée"
        else -> "État inconnu"
    }

    fun etape(nature: String): String = when (nature) {
        "demande_provisoire" -> "Vœux provisoires"
        "demande_definitive" -> "Vœux définitifs"
        else -> "Vœux"
    }

    fun avis(code: String): String = when (code) {
        "favorable" -> "Favorable"
        "reserve" -> "Réservé"
        "defavorable" -> "Défavorable"
        else -> "Autre"
    }

    fun appel(etat: String): String = when (etat) {
        "ouvert" -> "Ouvert"
        "transmis" -> "Transmis à la commission"
        "decide" -> "Jugé"
        "retire" -> "Retiré"
        "clos" -> "Clos"
        else -> ""
    }

    /** Un envoi exige au moins un vœu, sans doublon ; la signature est celle du compte, posée par le serveur. */
    fun saisieValide(destinations: List<String?>): Boolean {
        val choisies = destinations.filterNotNull()
        return choisies.isNotEmpty() && choisies.size == choisies.distinct().size
    }

    /** Questions à poser pour la destination choisie : les générales et les siennes. */
    fun questionsPour(toutes: List<QuestionDialogue>, destination: String): List<QuestionDialogue> =
        toutes.filter { it.destinationId == null || it.destinationId == destination }
}

private fun cheminFiche(id: String) = "/orientation/dialogue/fiches/${ApiClient.seg(id)}"

suspend fun ApiClient.mesFichesDialogue(): List<MaFicheDialogue> =
    get("/orientation/dialogue/mes-fiches", ListSerializer(MaFicheDialogue.serializer()))

suspend fun ApiClient.ficheDialogue(id: String): FicheDialogue = get(cheminFiche(id), FicheDialogue.serializer())

suspend fun ApiClient.deposerVoeuxDialogue(id: String, corps: DepotDialogueBody, cle: String? = null) =
    envoyerSansReponse("POST", "${cheminFiche(id)}/voeux", json.encodeToString(DepotDialogueBody.serializer(), corps), cle)

suspend fun ApiClient.confirmerVoeuxDialogue(id: String, accord: Boolean, motif: String?, cle: String? = null) =
    envoyerSansReponse("POST", "${cheminFiche(id)}/confirmation", json.encodeToString(AccordDialogueBody.serializer(), AccordDialogueBody(accord, motif?.trim()?.ifEmpty { null })), cle)

suspend fun ApiClient.avisEleveDialogue(id: String, texte: String, cle: String? = null) =
    envoyerSansReponse("POST", "${cheminFiche(id)}/avis-eleve", json.encodeToString(AvisEleveDialogueBody.serializer(), AvisEleveDialogueBody(texte.trim())), cle)

/** Nouvelle identification avant un geste sur une décision (`accepter`, `contester`, `retirer`). */
suspend fun ApiClient.preuveDialogue(id: String, geste: String, passkey: AuthentificateurPasskey, rpId: String): PreuveDialogue {
    val defi = post("${cheminFiche(id)}/defi", buildJsonObject { put("geste", geste) }.toString(), DefiDialogue.serializer())
    val reponse = passkey.signer(PasskeyPont.optionsConnexion(defi.options, rpId))
    return PreuveDialogue(defi.defiId, PasskeyPont.assertionPourServeur(reponse))
}

suspend fun ApiClient.repondreDecisionDialogue(id: String, accepte: Boolean, motif: String?, cle: String? = null, preuve: PreuveDialogue? = null) =
    envoyerSansReponse("POST", "${cheminFiche(id)}/reponse", json.encodeToString(ReponseDecisionDialogueBody.serializer(), ReponseDecisionDialogueBody(accepte, motif?.trim()?.ifEmpty { null }, preuve)), cle)

suspend fun ApiClient.retirerAppelDialogue(id: String, cle: String? = null, preuve: PreuveDialogue? = null) =
    envoyerSansReponse("POST", "${cheminFiche(id)}/appel/retrait", json.encodeToString(RetraitDialogueBody.serializer(), RetraitDialogueBody(preuve)), cle)
