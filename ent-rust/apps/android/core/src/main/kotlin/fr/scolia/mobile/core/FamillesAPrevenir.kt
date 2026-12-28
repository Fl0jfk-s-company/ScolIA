package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Familles à prévenir » (socle 8, N8 et N13) : la vie scolaire note le résultat de ses appels aux familles qu'aucun message
 * n'a atteintes et classe les SMS reçus. Journal, preuve et réglages des envois : web.
 * Sources : `ent-api/src/ntf_pilotage_routes.rs`. Miroir : `FamillesAPrevenir.swift`.
 */
object FamillesAPrevenir {
    val MODULE = Module("FAMILLES_A_PREVENIR", "Familles à prévenir", 244, "relances")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("notifications.avis_voir") }

    val RESULTATS = listOf(
        "joint" to "Jointe",
        "message_laisse" to "Message laissé",
        "pas_de_reponse" to "Pas de réponse",
        "numero_faux" to "Numéro faux",
        "courrier_envoye" to "Courrier envoyé",
    )

    const val MESSAGE_COUPURE = "Pas de réseau : rien n'a été noté."

    fun resume(b: BilanAvis) =
        "Aujourd'hui : ${b.prevenues} destinataire(s), ${b.lues} ont ouvert, ${b.aVerifier} à vérifier, ${b.nonJointes} non joint(s)."
}

@Serializable
data class BilanAvis(
    val prevenues: Int,
    val lues: Int,
    @SerialName("a_verifier") val aVerifier: Int,
    @SerialName("non_jointes") val nonJointes: Int,
)

@Serializable
data class FamilleAPrevenir(
    val id: String,
    val libelle: String,
    val eleve: String? = null,
    val destinataire: String,
    val echeance: String,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

@Serializable
data class SmsRecu(
    val id: String,
    @SerialName("recu_le") val recuLe: String,
    val expediteur: String,
    val personne: String? = null,
    val texte: String,
    val traite: Boolean = false,
)

suspend fun ApiClient.bilanAvis(): BilanAvis = get("/notifications/bilan", BilanAvis.serializer())

suspend fun ApiClient.famillesAPrevenir(): List<FamilleAPrevenir> =
    get("/notifications/a-prevenir", ListSerializer(FamilleAPrevenir.serializer()))

suspend fun ApiClient.noterResultatAppel(id: String, resultat: String, cle: String? = null) =
    envoyerSansReponse("POST", "/notifications/a-prevenir/${ApiClient.seg(id)}/resultat", """{"resultat":"$resultat"}""", cle)

suspend fun ApiClient.smsRecus(): List<SmsRecu> = get("/notifications/sms-recus", ListSerializer(SmsRecu.serializer()))

suspend fun ApiClient.traiterSms(id: String, cle: String? = null) =
    envoyerSansReponse("POST", "/notifications/sms-recus/${ApiClient.seg(id)}/traiter", null, cle)
