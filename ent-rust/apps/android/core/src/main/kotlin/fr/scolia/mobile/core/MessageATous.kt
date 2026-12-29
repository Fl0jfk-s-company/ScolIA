package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Message à tous » (socle 8, N9) : envoyer depuis le téléphone un message à l'établissement ou à une classe (car en retard,
 * fermeture…), le valider à quatre yeux, l'annuler ou l'arrêter, voir qui l'a lu. Le serveur juge les droits, les blocages
 * et le délai. Sources : `ent-api/src/ntf_routes.rs`, `ent-db/src/ntf/diffusion_db.rs`. Miroir : `MessageATous.swift`.
 */
object MessageATous {
    val MODULE = Module("MESSAGE_A_TOUS", "Message à tous", 245, "message")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("notifications.diffuser") || c.a("notifications.diffusion.valider"))
    }

    val CIBLES = listOf("familles" to "Les familles", "personnels" to "Le personnel", "tous" to "Tout le monde")

    const val MESSAGE_COUPURE = "Pas de réseau : vérifiez la liste des messages avant de recommencer."

    fun erreur(titre: String, texte: String, classeChoisie: Boolean, parClasse: Boolean): String? = when {
        titre.isBlank() -> "Donnez un titre."
        texte.isBlank() -> "Écrivez le message."
        parClasse && !classeChoisie -> "Choisissez la classe."
        else -> null
    }

    fun libelleStatut(statut: String) = when (statut) {
        "apercu" -> "À confirmer"
        "en_attente_validation" -> "À valider"
        "en_delai" -> "Part bientôt"
        "en_cours" -> "En cours"
        "terminee" -> "Envoyé"
        "suspendue" -> "Suspendu"
        "annulee" -> "Annulé"
        else -> "Inconnu"
    }

    fun libelleBlocage(code: String) = when (code) {
        "numero_de_telephone" -> "Le texte contient un numéro de téléphone."
        "montant" -> "Le texte contient un montant."
        "sante" -> "Le texte parle de santé."
        "discipline" -> "Le texte parle de discipline."
        "texte_trop_long" -> "Le texte est trop long."
        "texte_vide" -> "Écrivez le message."
        else -> "À vérifier : ${code.replace('_', ' ')}."
    }

    /** Gestes que le serveur accepte selon le statut : couples (chemin, bouton). */
    fun gestes(statut: String, peutValider: Boolean = true): List<Pair<String, String>> = when (statut) {
        "en_attente_validation" -> listOfNotNull(("valider" to "Valider").takeIf { peutValider }, "annuler" to "Annuler")
        "en_delai" -> listOf("annuler" to "Annuler")
        "en_cours" -> listOf("arreter" to "Arrêter")
        else -> emptyList()
    }

    /** On ne confirme ni ne valide un message sans pouvoir le lire en entier. */
    fun aRelire(statut: String) = statut == "apercu" || statut == "en_attente_validation"

    fun termine(statut: String) = statut == "terminee" || statut == "suspendue"

    fun personnes(n: Int) = if (n == 1) "1 personne" else "$n personnes"
}

/** Corps de `POST /notifications/diffusions/apercu`. */
@Serializable
data class DemandeDiffusion(
    val titre: String,
    val texte: String,
    @SerialName("audience_type") val audienceType: String,
    @SerialName("audience_ref") val audienceRef: String? = null,
    val cible: String,
    @SerialName("canal_push") val canalPush: Boolean = true,
    @SerialName("canal_email") val canalEmail: Boolean = true,
    @SerialName("canal_sms") val canalSms: Boolean = false,
    @SerialName("texte_c0") val texteC0: Boolean = false,
)

@Serializable
data class DiffusionPreparee(
    val id: String,
    val titre: String,
    val texte: String = "",
    val statut: String,
    val empreinte: String,
    @SerialName("nb_personnes") val nbPersonnes: Int = 0,
    @SerialName("nb_exclus") val nbExclus: Int = 0,
    @SerialName("nb_non_joignables") val nbNonJoignables: Int = 0,
    @SerialName("quatre_yeux") val quatreYeux: Boolean = false,
    /** Vrai seulement pour un autre que l'auteur, qui a le droit de valider. */
    @SerialName("peut_valider") val peutValider: Boolean = false,
    @SerialName("texte_externe") val texteExterne: String = "",
    val bloquants: List<String> = emptyList(),
    val avertissements: List<String> = emptyList(),
    @SerialName("remise_simulee") val remiseSimulee: Boolean = false,
)

@Serializable
data class SuiviLecture(
    val transmis: Int,
    val lus: Int,
    @SerialName("non_lus") val nonLus: Int,
    @SerialName("non_joignables") val nonJoignables: Int,
    val relancable: Boolean = false,
)

@Serializable
data class ClasseDiffusion(val id: String, val libelle: String)

suspend fun ApiClient.diffusionsPreparees(): List<DiffusionPreparee> =
    get("/notifications/diffusions", ListSerializer(DiffusionPreparee.serializer()))

suspend fun ApiClient.classesPourDiffusion(jour: String): List<ClasseDiffusion> =
    get("/referentiel/classes?jour=${ApiClient.seg(jour)}", ListSerializer(ClasseDiffusion.serializer()))

suspend fun ApiClient.apercuDiffusion(corps: DemandeDiffusion, cle: String? = null): DiffusionPreparee =
    post("/notifications/diffusions/apercu", json.encodeToString(DemandeDiffusion.serializer(), corps), DiffusionPreparee.serializer(), cle = cle)

suspend fun ApiClient.confirmerDiffusion(id: String, empreinte: String, cle: String? = null): DiffusionPreparee =
    post("/notifications/diffusions/${ApiClient.seg(id)}/confirmer", """{"empreinte":"$empreinte"}""", DiffusionPreparee.serializer(), cle = cle)

/** `valider`, `annuler`, `arreter` ou `relancer` (la relance revient « à confirmer »). */
suspend fun ApiClient.gesteDiffusion(id: String, geste: String, cle: String? = null) =
    envoyerSansReponse("POST", "/notifications/diffusions/${ApiClient.seg(id)}/$geste", null, cle)

suspend fun ApiClient.suiviDiffusion(id: String): SuiviLecture =
    get("/notifications/diffusions/${ApiClient.seg(id)}/suivi", SuiviLecture.serializer())
