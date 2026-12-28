package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Objets confisqués » (socle 13, D2) : noter l'objet retiré à un élève au moment même, puis le rendre. Chacun voit les
 * siens ; la vie scolaire voit tout (le serveur décide) et peut rendre sans avoir le droit de confisquer. Sources : `ent-db/src/discipline_d2.rs`. Miroir : `Confiscations.swift`.
 */
object Confiscations {
    val MODULE = Module("CONFISCATIONS", "Objets confisqués", 237, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("punitions.donner") || MesPunitions.voitASuivre(c.droits))
    }

    val OBJETS = listOf(
        "telephone" to "Téléphone",
        "ecouteurs" to "Écouteurs",
        "objet_dangereux" to "Objet dangereux",
        "autre" to "Autre objet",
    )
    val REMISES = listOf("eleve_fin_journee" to "À l'élève en fin de journée", "famille" to "À la famille")

    const val MESSAGE_COUPURE = "Pas de réseau : réessayez, la saisie ne sera pas enregistrée deux fois."
    private const val DESCRIPTION_MAX = 200

    fun libelleObjet(code: String) = OBJETS.firstOrNull { it.first == code }?.second ?: code
    fun libelleRemise(code: String) = REMISES.firstOrNull { it.first == code }?.second ?: code

    /** Le serveur refuse ces objets sans description (`Refus::DescriptionObligatoire`). */
    fun descriptionObligatoire(objet: String) = objet == "autre" || objet == "objet_dangereux"

    fun erreur(eleveId: String?, objet: String, description: String): String? {
        if (eleveId == null) return "Choisissez l'élève."
        val d = description.trim()
        if (d.isEmpty() && descriptionObligatoire(objet)) return "Décrivez l'objet."
        if (d.codePointCount(0, d.length) > DESCRIPTION_MAX) return "Description : $DESCRIPTION_MAX caractères au plus."
        return null
    }

    fun intention(c: SaisieConfiscation): String = "confiscation:${c.eleveId}:${c.objet}:${c.remisePrevue}:${c.description}"
}

/** Corps de `POST /discipline/confiscations`. */
@Serializable
data class SaisieConfiscation(
    @SerialName("eleve_id") val eleveId: String,
    val objet: String,
    val description: String? = null,
    @SerialName("remise_prevue") val remisePrevue: String,
)

@Serializable
data class ObjetConfisque(
    val id: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val objet: String,
    val description: String? = null,
    @SerialName("remise_prevue") val remisePrevue: String,
    @SerialName("confisque_le") val confisqueLe: String,
)

suspend fun ApiClient.objetsConfisques(): List<ObjetConfisque> =
    get("/discipline/confiscations", ListSerializer(ObjetConfisque.serializer()))

suspend fun ApiClient.confisquerObjet(corps: SaisieConfiscation, cle: String? = null) =
    envoyerSansReponse("POST", "/discipline/confiscations", json.encodeToString(SaisieConfiscation.serializer(), corps), cle)

suspend fun ApiClient.rendreObjet(id: String, aQui: String, cle: String? = null) =
    envoyerSansReponse("POST", "/discipline/confiscations/${ApiClient.seg(id)}/rendre", """{"rendu_a":"$aQui"}""", cle)
