package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Actions à la suite (socle 30, CH6) : de 2 à 5 étapes (messages, absences annoncées), une carte à la fois ----------
// Chaque étape a sa carte, confirmée à part ; la suivante ne se prépare qu'après la précédente.

@Serializable
data class EtapePlanIa(
    val rang: Int,
    @SerialName("commande_code") val commandeCode: String = "",
    val etat: String,
    @SerialName("brouillon_id") val brouillonId: String? = null,
)

@Serializable
data class PlanIa(val id: String, val etapes: List<EtapePlanIa> = emptyList(), val termine: Boolean = false)

@Serializable
private data class NouveauPlanIaBody(val commandes: List<String>)

@Serializable
private data class BrouillonMessageBody(@SerialName("fil_id") val filId: String, val corps: String)

@Serializable
private data class IdCree(val id: String)

@Serializable
private data class CarteEtape(@SerialName("brouillon_id") val brouillonId: String)

object PlansIa {
    const val TITRE = "Actions à la suite"
    const val EXPLICATION = "De 2 à 5 étapes, une carte à la fois : chacune ne s'exécute que quand vous la confirmez."
    const val COMMANDE = "message.envoyer_brouillon"
    const val MIN = 2
    const val MAX = 5

    fun libelleAction(commande: String) = if (commande == AbsenceAnnoncee.COMMANDE) "Absence annoncée" else "Message"

    fun libelleEtape(etat: String) = when (etat) {
        "prevue" -> "À préparer"
        "preparee" -> "Carte à confirmer"
        "executee" -> "Fait"
        "abandonnee" -> "Arrêté"
        "echec" -> "Échec"
        else -> "—"
    }

    fun avancement(p: PlanIa): String {
        val n = p.etapes.count { it.etat == "executee" }
        val s = if (n > 1) "s" else ""
        return "$n étape$s faite$s sur ${p.etapes.size}"
    }

    /** La première étape qui n'est pas terminée. */
    fun courante(p: PlanIa): EtapePlanIa? = p.etapes.firstOrNull { it.etat == "prevue" || it.etat == "preparee" }
}

suspend fun ApiClient.plansIa(): List<PlanIa> = get("/ia/plans", ListSerializer(PlanIa.serializer()))

suspend fun ApiClient.planIa(id: String): PlanIa = get("/ia/plans/${ApiClient.seg(id)}", PlanIa.serializer())

suspend fun ApiClient.creerPlanIa(commandes: List<String>, cle: String? = null): PlanIa =
    post("/ia/plans", json.encodeToString(NouveauPlanIaBody.serializer(), NouveauPlanIaBody(commandes)), PlanIa.serializer(), cle = cle)

suspend fun ApiClient.arreterPlanIa(id: String, rang: Int, cle: String? = null) {
    envoyerSansReponse("POST", "/ia/plans/${ApiClient.seg(id)}/etapes/$rang", "{\"vers\":\"abandonnee\"}", cle)
}

/**
 * Enregistre le message comme brouillon de messagerie puis prépare la carte de l'étape ; **rien n'est envoyé**.
 * Rend l'identifiant de la carte ; refusée, le brouillon de messagerie est retiré.
 */
suspend fun ApiClient.preparerEtapeIa(plan: String, rang: Int, filId: String, texte: String, cle: String? = null): String {
    val brouillon = post(
        "/messagerie/brouillons",
        json.encodeToString(BrouillonMessageBody.serializer(), BrouillonMessageBody(filId, texte)),
        IdCree.serializer(),
        cle = cle,
    ).id
    val corps = buildJsonObject {
        put("parametres", buildJsonArray { add(buildJsonObject { put("nom", "brouillon_id"); put("uuid", brouillon) }) })
    }.toString()
    return try {
        post("/ia/plans/${ApiClient.seg(plan)}/etapes/$rang/preparer", corps, CarteEtape.serializer(), cle = cle?.let { "$it-carte" }).brouillonId
    } catch (e: ErreurApi) {
        // Coupure : on ne sait pas si la carte existe, le brouillon reste (la clé rejouée rend la même réponse).
        if (e !is ErreurApi.HorsLigne) runCatching { envoyerSansReponse("DELETE", "/messagerie/brouillons/${ApiClient.seg(brouillon)}", null) }
        throw e
    }
}

/** Prépare la carte d'une étape d'absence annoncée avec les choix de la personne ; rien n'est enregistré avant la confirmation. */
suspend fun ApiClient.preparerEtapeAbsenceIa(plan: String, rang: Int, corps: PreparerBrouillonIaBody, cle: String? = null): String =
    post(
        "/ia/plans/${ApiClient.seg(plan)}/etapes/$rang/preparer",
        json.encodeToString(PreparerBrouillonIaBody.serializer(), corps),
        CarteEtape.serializer(),
        cle = cle,
    ).brouillonId
